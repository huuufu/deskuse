---
title: "隔离模式及其限制"
description: "host、vdesktop、sandbox 和 hyperv 隔离模式目前实际做了什么：只有 host 是完整的，Shell 和文件工具始终在宿主机上运行。"
sidebar:
  label: "隔离模式"
  order: 90
---

四种隔离模式中只有 `host` 是完整的：`vdesktop` 与 `host` 操作的是同一个桌面；`sandbox`（本意用于 Windows 沙盒）和 `hyperv`（本意用于 Hyper-V 虚拟机）会把图形界面操作发给一个需要你自己搭建的 Guest Agent（来宾代理）；而 Shell、文件、文档和浏览器工具始终在运行服务器的那台电脑上执行。

对服务器所在的电脑来说，任何一种模式都不构成安全边界。如果你需要安全边界，请把整个服务器放在虚拟机或单独的 Windows 账户中运行：[在虚拟机中运行](../guides/run-in-a-vm.md)。

## 各模式的状态

| 模式 | 代码实际做了什么 | 状态 |
| --- | --- | --- |
| `host`（默认） | 在你的交互式桌面上截屏并发送输入 | 完整 |
| `vdesktop` | 换了个标签的同一个宿主驱动。不会创建单独的桌面或 Windows 虚拟桌面；`isolation.vdesktop_name` 从未被读取。状态文字也如实说明：“Same as host: acts on the interactive desktop, no separate desktop and no isolation”。 | 未实现：行为与 `host` 完全相同 |
| `sandbox` | 通过 HTTP 把每个图形界面操作发送到位于 `isolation.guest_agent_host:guest_agent_port` 的 Guest Agent | 部分实现：没有任何组件会启动 Windows 沙盒、写入 `.wsb` 文件、把程序复制进去或配置网络。`isolation.sandbox_shared_dir` 会被创建成一个空文件夹，但不会被使用。 |
| `hyperv` | 同一个客户端，指向与 `sandbox` 相同的地址和令牌 | 部分实现，除了标签之外与 `sandbox` 完全相同。`isolation.hyperv_vm_name` 从未被读取；代码中不存在任何 Hyper-V 调用。 |

模式的初始值是 `config.json` 中的 `isolation.default_mode`，运行时可以通过 `switch_mode` 操作更改。这个操作属于 L3：使用 `--strict-approvals` 时每次都会询问你，没有“允许同类操作”；审批提示关闭时（默认），它会无需确认直接执行。除非你配置了 Guest Agent，否则无论哪种审批模式，切换到 `sandbox` 或 `hyperv` 都会被拒绝。“配置了”是指：`isolation.default_mode` 是 `sandbox` 或 `hyperv`，或者 `isolation.guest_agent_host` 指向另一台机器（任何写法的环回地址都不算，例如默认的 `127.0.0.1`、`localhost` 或 `[::1]`；这项检查只读文本，不解析名称）。切换会清空缓存的观测。代码：`crates/winuse-isolation/src/lib.rs`。

只有按上述方式配置了 Guest Agent，状态报告才会把 `sandbox` 和 `hyperv` 标为可用。它不会去联系 Guest Agent。

## 始终不经过隔离的部分

只有 12 种图形界面操作会发到来宾系统：列出窗口、观测、点击、移动指针、输入、快捷键、滚动、拖拽、窗口控制、启动应用、读取和写入剪贴板文本。`find`，以及用 `find` 指定目标的操作，依靠对来宾系统的一次观测：它们只知道观测画面里有什么，最多 120 个元素，滚动到可见范围之外的内容则不知道。其余所有操作在任何模式下都在宿主机上运行：

- `shell_start`、`shell_read`、`shell_input`、`shell_kill`、`sys_list_processes`；
- `fs_list`、`fs_read`、`fs_write`、`fs_edit`、`fs_search`；
- `doc_excel_read`、`doc_excel_write`、`doc_word_read`、`doc_word_write`、`doc_pdf_read`、`doc_csv_query`；
- `browser_list_tabs`、`browser_navigate`、`browser_dom_snapshot`、`browser_scrape`。

等待文件的 `wait` 也是在宿主机上查找文件。有三个操作只能用于宿主机的桌面，在来宾模式下会以 `NOT_SUPPORTED` 拒绝：`read`、`zoom` 和 `point`。把文件放到剪贴板也是如此。

所以在 `sandbox` 模式下，如果模型使用 Shell 或文件工具，“删除下载文件夹”这样的请求仍然会在你真实的电脑上执行。

## Guest Agent

`deskuse.exe guest-agent` 会运行一个小型 HTTP 服务器，在它所在的机器上执行图形界面操作。

| 属性 | 值 |
| --- | --- |
| 地址 | 默认为 `127.0.0.1:18945`（`--host`、`--port`）。使用默认地址时，宿主机无法访问它；要让宿主机能访问，必须把它绑定到一个网络地址。 |
| 传输 | 明文 HTTP。截图、输入的文字和剪贴板内容会以未加密形式在网络上传输。 |
| 认证 | `Authorization: Bearer <token>`。令牌来自 `--token`，或者来自 Guest Agent 所加载的 `config.json` 中的 `isolation.guest_agent_token`。在虚拟机中，那是来宾系统自己的文件，其中的随机值与宿主机的不同；在服务器所在的电脑上使用默认数据目录时，二者是同一个文件，所以 Guest Agent 和宿主机共用同一个令牌。如果 `config.json` 中的 `guest_agent_token` 为空，Guest Agent 启动时会用一个新的随机值替换它。令牌为空或只含空白时（包括 `--token ""`），Guest Agent 会拒绝启动；而且当预期的令牌为空时，它的检查绝不会接受任何请求。 |
| 策略 | 程序内置的默认策略。来宾系统中不会读取你的 `policy.yaml`。 |
| 守护机制 | 无：来宾系统内没有紧急停止快捷键，不会因你的输入而暂停，没有实时浮层 |
| 审批 | 来宾系统中没有；由宿主机在转发调用之前做决定 |

Guest Agent 上的 `/health` 不需要令牌就会响应。

### 旧版本的 Guest Agent

DeskUse 2.1.1 或更早版本的 Guest Agent，并不认识这个版本可能提出的所有请求。宿主机会查明这一点，并以 `NOT_SUPPORTED` 拒绝 `move`、`modifiers`、`hold_ms`、`repeat` 和 `via`；旧版本认识的功能照常可用。请在来宾系统中更新 DeskUse，然后重新启动 Guest Agent。

## 来宾模式下被跳过的检查

在 `sandbox` 和 `hyperv` 模式下，宿主机拿不到来宾系统的实时窗口信息，所以下列宿主机端检查不会对图形界面操作运行：

- 输入前确认目标窗口位于前台；
- 拒绝点击被其他窗口遮挡的点；
- 拒绝对服务器自己的窗口和控制台的操作；
- 拒绝不在任何显示器上的坐标；
- 确认编号元素没有变化的实时 UI Automation 探测，以及对已移动元素的重新查找；
- 依赖窗口的策略规则：敏感窗口（包括对 `window_control` 的拒绝）、终端和管理程序、聊天和邮件应用。按坐标点击完全不做元素检查；点击编号元素时，只会与观测中记录的名称比对；不指定目标的 `type` 调用，不会检查当前拥有键盘焦点的控件；
- 严格审批模式下按拥有键盘焦点的控件对 Enter 和空格键进行的评级。

操作后的截图是来宾系统返回的一次完整观测，不带编号标记。它在一段固定时间之后截取，因为宿主机看不到来宾系统的画面何时稳定下来；返回结果中也没有 `screen` 字段。`launch_app` 不会等待程序的窗口出现，`background` 也不起作用。

[实时浮层](./human-control.md#the-live-overlay)不显示来宾系统里发生的事：没有指针，没有方框，屏幕边缘也不发光。你停止 AI 或接管控制权时，以及 AI 发来消息时，状态条仍会出现在宿主机上。

紧急停止、人工接管、[只看不动](./human-control.md#look-only)，以及不需要窗口信息的策略规则（针对输入文字和剪贴板写入的拒绝模式、启动规则、高风险快捷键清单、速率限制），仍然在宿主机上生效，因为每个调用都会先经过宿主机。宿主机监视的是自己的鼠标和键盘，而不是来宾系统的：宿主机上的输入会让下一个操作等待，但不会打断正在来宾系统中运行的操作。来宾系统中的操作不会等待宿主机上其他应用的 DeskUse 服务器。

## 替代做法

- **如果需要真正的边界：** 把整个服务器安装并运行在虚拟机内，或运行在单独的标准 Windows 账户下。这样 Shell 和文件工具也会在这个边界之内操作。参见[在虚拟机中运行](../guides/run-in-a-vm.md)。
- **不要依赖 `vdesktop`。** 它就是宿主机的桌面。
- **不要在服务器所在的电脑上运行 Guest Agent。** 来宾模式会跳过宿主机端的窗口检查。使用默认地址时，服务器拒绝切换到来宾模式，Shell 和启动工具也拒绝启动 `guest-agent`；但如果你把 `isolation.default_mode` 设为某个来宾模式，或者把另一个地址的端口转发到这台电脑，那么在那里应答的任何程序都会收到图形界面操作，而这些操作没有经过上述检查。

## 相关页面

- [安全模型与默认行为表](./security-model.md)
- [威胁模型](./threat-model.md)
- [配置参考](../reference/config.md)（`isolation` 部分）
- [核心概念概览](./index.md)
