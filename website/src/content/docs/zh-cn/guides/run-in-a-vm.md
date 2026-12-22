---
title: "在虚拟机或单独的 Windows 账户中运行"
description: "内置的隔离模式能力有限。要获得真正的隔离边界，请在虚拟机中或单独的 Windows 账户下运行 DeskUse。"
sidebar:
  label: 在虚拟机中运行
  order: 90
---

要在 Windows 上隔离 Computer Use（让 AI 操作电脑）智能体，请把整个 DeskUse 服务器放进虚拟机，或放在单独的 Windows 标准账户下运行；如果 AI 客户端运行在本机，也要把客户端一起放进去。原因是服务器的 Shell、文件和 GUI 工具作用于它所在的那台机器和那个账户。

## 为什么

- 每个工具都以启动服务器的那个账户的权限行事：它的文件、它已登录的浏览器会话、它的网络。
- 审批提示默认关闭，而且拒绝规则匹配的是文本模式，不是沙箱（[安全模型](../concepts/security-model.md)）。
- 内置的隔离模式帮不上忙：`vdesktop` 就是宿主机桌面；在 `sandbox` 或 `hyperv` 模式下，Shell、文件、文档和浏览器工具仍在宿主机上运行（[隔离模式](../concepts/isolation-modes.md)）。

虚拟机或单独的账户能一次性把所有工具都围在边界之内。本项目还没有对这些配置做过端到端测试；下面的步骤是根据服务器的工作方式推出来的。

## 方案 1：把整个服务器放进虚拟机

这种方式隔离得最彻底。任何能运行带桌面会话的 Windows 11 的虚拟化平台都可以，例如 Hyper-V。

1. 创建一个 Windows 11 虚拟机并登录其桌面。AI 工作期间，请保持该会话打开且未锁定：锁定的或非交互式的会话无法截屏。
2. 把发布文件夹复制到虚拟机中，例如 `C:\Tools\deskuse\`。按[安装](../start/install.md)页面的说明核对校验和。
3. 在虚拟机中运行 `C:\Tools\deskuse\deskuse.exe doctor`，检查 `winrt_ocr_available` 和 `monitors`。
4. 用以下两种方式之一连接客户端：
   - **客户端在虚拟机里：** 在虚拟机中安装你的编程智能体（Claude Code、Cursor、Codex……），按[客户端页面](../clients/index.md)的说明通过 stdio 添加服务器。
   - **云端客户端：** 在虚拟机中以 HTTP 模式启动服务器，并按[远程访问](./remote-access.md)的说明，从虚拟机内部为它开通公网地址。配对码显示在虚拟机里的控制台中。
5. 只给虚拟机提供任务所需的东西。避免共享存有个人文件的文件夹、共享剪贴板、映射驱动器和已保存的登录信息。你共享出去的任何东西，AI 都能访问到。

数据目录（`%LOCALAPPDATA%\DeskUse`）在虚拟机内部创建，因此其中的密钥也留在虚拟机里。

Windows 沙盒（Windows Sandbox）同样是带桌面的虚拟机，但关闭后就会被丢弃，所以每次都要重新复制发布文件夹，并重新连接客户端。在 Windows 沙盒中运行服务器尚未测试。

## 方案 2：单独的 Windows 标准账户

这种方式不需要虚拟机，但隔离较弱：该账户与你共用这台电脑、网络，以及 Windows 权限允许它读取的任何文件夹。

1. 在 Windows 设置中创建一个本地**标准**（非管理员）账户。
2. 登录该账户（使用“切换用户”，让你自己的会话保持打开）。服务器需要该账户的桌面是当前活动且未锁定的会话，才能截屏。
3. 把发布文件夹复制到该账户能读取的位置，例如 `C:\Tools\deskuse\`，并在那里运行你的客户端和服务器。
4. 检查该账户能访问哪些地方。其他账户的个人文件夹默认受保护，但其他驱动器上或 `C:\` 下的文件夹可能对所有用户都可读或可写。
5. 不要在该账户的浏览器中登录你的个人账号。

无论策略怎么规定，Windows 本身都会阻止标准账户修改 `C:\Windows` 和 `C:\Program Files` 中的大部分内容，并且没有管理员密码就无法启动需要提升权限的程序。

## 方案 3：通过 Guest Agent 只隔离 GUI 操作

`sandbox` 和 `hyperv` 模式只把 12 种 GUI 操作发送给虚拟机中的 Guest Agent（来宾代理）。Shell、文件、文档和浏览器工具仍在你的宿主机上运行。只有在你理解这一限制的前提下才使用它；本项目尚未对它做过端到端测试。

你需要自己准备：

1. 一个装有 Windows、带交互式桌面的虚拟机，并把发布文件夹复制进去。请使用与宿主机相同的版本。DeskUse 2.1.1 或更早版本的 Guest Agent 仍然可用，但会拒绝它不认识的内容：在你更新虚拟机中的 DeskUse 并重新启动 Guest Agent 之前，`move`、`modifiers`、`hold_ms`、`repeat` 和拖拽的 `via` 点都会以 `NOT_SUPPORTED` 结束。
2. 在虚拟机中，用宿主机能访问到的地址和你自选的令牌启动 Guest Agent：

   ```powershell
   & "C:\Tools\deskuse\deskuse.exe" guest-agent --host <vm-address> --port 18945 --token <long-random-token>
   ```

   在虚拟机的防火墙中放行该端口。虚拟机中的其他进程可以从命令行看到这个令牌。没有令牌时 Guest Agent 拒绝启动：不加 `--token` 时，它使用虚拟机自己的 `config.json` 中的 `isolation.guest_agent_token`（首次启动时写入的随机值）；传入空令牌则会报错并停止。
3. 在宿主机上，把 `config.json` 中的 `isolation.guest_agent_host`、`isolation.guest_agent_port` 和 `isolation.guest_agent_token` 设为相同的值，然后重启服务器。
4. 用 `switch_mode` 操作切换模式（`sandbox` 或 `hyperv`；两者使用同一个 Guest Agent），或者设置 `isolation.default_mode`。只有当 `isolation.guest_agent_host` 填的是非环回地址（虚拟机的地址），或者 `isolation.default_mode` 已经是来宾模式时，服务器才允许切换；如果你是通过转发到这台电脑自身地址的端口访问虚拟机，请改为设置 `isolation.default_mode`。使用 `--strict-approvals` 时，每次切换都会询问你。

限制：流量是明文 HTTP，所以截图和输入的文本会以未加密的形式经过虚拟机网络。Guest Agent 使用内置的默认策略，没有自己的紧急停止快捷键，不会因你的输入而暂停，也没有实时浮层；宿主机上的浮层不显示来宾系统里发生的事。`read`、`zoom`、`point` 和剪贴板上的文件在来宾模式下不可用。这种模式下会跳过若干宿主机端的检查，而且在审批关闭时，AI 可以不经询问自己切回 `host` 模式。详见[隔离模式](../concepts/isolation-modes.md)。

## 不能依赖的东西

- `vdesktop` 模式：它只是换了个名字的宿主机桌面。
- 只用 `sandbox` 或 `hyperv` 模式：模型仍可以在宿主机上使用 Shell 和文件工具。
- `allowed_roots`：它只限制文件工具的写入，不限制读取、Shell 命令或 GUI 操作。
- 把 `--strict-approvals` 当作边界：它只是给一份操作清单加上提示；写入和许多命令仍然无需确认直接执行。

## 相关页面

- [安全模型和默认行为表](../concepts/security-model.md)
- [威胁模型](../concepts/threat-model.md)
- [操作指南](./index.md)
