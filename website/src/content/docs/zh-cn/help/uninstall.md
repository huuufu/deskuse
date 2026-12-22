---
title: "卸载并删除全部数据"
description: "彻底卸载 DeskUse：停止运行、关闭开机自启动、删除程序目录和数据目录，并清理 Tailscale 节点和客户端令牌。"
sidebar:
  order: 50
---

要彻底移除 DeskUse：先把它从各个 AI 客户端中删除，停止运行，执行 `deskuse.exe autostart --disable`，删除程序目录和数据目录 `%LOCALAPPDATA%\DeskUse`，再清理它用过的 Tailscale 节点或 Funnel。

它没有安装程序，所以 Windows 的已安装应用列表里没有它。请按顺序操作：第 1 步和第 3 步需要用到程序，而第 4 步会把程序删掉。

下面的命令使用 `C:\Tools\deskuse\deskuse.exe`。请换成你自己的程序目录。

## 1. 从 AI 客户端中删除

- **本机客户端**（Claude Code、Cursor、Codex、VS Code 等）：下面的命令会从 DeskUse 在这台电脑上找到的每个客户端中移除 `deskuse` 这一项：

  ```powershell
  C:\Tools\deskuse\deskuse.exe connect --remove --all
  ```

  如果这个名字的条目是一个地址或另一个程序，命令会保留它并告诉你。请写上客户端的名字来移除它，例如 `connect --remove cursor`。

  对于其他客户端、单个项目中的设置，或者程序已经被你删掉的情况，请手动删除这一项。每个[客户端页面](../clients/index.md)都写明了它在哪里。然后重新启动客户端。
- **Gemini 应用：** 在 Gemini 设置的 Connected Apps 中删除这个自定义应用。如果你上传过技能，也把它从你的技能中删掉。见 [Gemini 应用](../clients/gemini-app.md)和 [Gemini 技能](../guides/gemini-skill.md)。
- **claude.ai 或 Claude Desktop 的自定义连接器：** 删除这个连接器。见 [Claude Desktop 和 claude.ai](../clients/claude-desktop.md)。
- **其他远程客户端：** 在它们的设置中删除这个服务器。

服务器没有列出或撤销已配对客户端的界面。第 5 步删除数据目录时，电脑这一侧保存的所有令牌都会被删除。

## 2. 停止服务器

- **托盘中的副本：** 打开托盘菜单，选择**退出 DeskUse**。如果是在命令行窗口中启动的，在那个窗口里按 <kbd>Ctrl</kbd>+<kbd>C</kbd>。
- **stdio 副本：** 关闭启动它们的 AI 客户端。

正常退出也会停止隧道。如果服务器曾经打开了你已安装的 Tailscale 客户端的 Funnel，退出时会把它关掉。

## 3. 关闭开机自启动

运行：

```powershell
C:\Tools\deskuse\deskuse.exe autostart --disable
```

这会删除当前用户的启动项，不需要管理员权限。要确认结果，可以运行 `autostart --status`，`enabled` 应为 `false`。

如果你已经删掉了程序，就需要手动删除这个启动项。它是 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下名为 `DeskUseRS` 的值：

```powershell
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'DeskUseRS'
```

每个 Windows 用户只有一个这样的启动项，该用户下的所有程序副本共用它。

**如果你安装过 Chrome 扩展，** 在删除程序之前还要运行：

```powershell
C:\Tools\deskuse\deskuse.exe chrome-uninstall
```

它会删除原生消息主机的注册项和扩展文件夹，并在 `config.json` 中关闭 Chrome 工具。然后在 `chrome://extensions` 中移除“DeskUse Browser Bridge”（如果在 Edge 中加载过，也在 `edge://extensions` 中移除）。

如果你已经删掉了程序，就手动清理：`%LOCALAPPDATA%\DeskUse` 下的 `chrome-extension`、`chrome-host`、`chrome-bridge` 文件夹（即使数据目录在别处，它们也在这里），以及 `HKCU\Software\Google\Chrome\NativeMessagingHosts`、`HKCU\Software\Microsoft\Edge\NativeMessagingHosts`、`HKCU\Software\Chromium\NativeMessagingHosts` 下的 `com.deskuse.chrome_bridge` 项。参见 [Chrome 扩展指南](../guides/chrome-extension.md#uninstall)。

## 4. 删除程序目录

删除你解压出来的文件夹，例如 `C:\Tools\deskuse`。除了数据目录、启动项，以及 Chrome 扩展的文件夹和注册项（如果你安装过扩展，见第 3 步）之外，服务器不保留任何自己的文件。如果你用过 `connect`，客户端的配置文件旁边会有一份添加 DeskUse 之前的副本，文件名以 `.before-deskuse` 结尾，有多份时依次是 `.before-deskuse-2` 等；不需要就删掉它们。应 AI 客户端请求创建的文件会留在原来保存的位置。

## 5. 删除数据目录

数据目录默认是 `%LOCALAPPDATA%\DeskUse`：

```powershell
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\DeskUse"
```

它也可能在别的位置：

- 如果你用 `--config <path>\config.json` 启动过服务器，数据就在那个 `config.json` 所在的文件夹里（除非该文件设置了 `data_dir` 或 `policy_path`）。
- 如果你设置过环境变量 `DESKUSE_DATA_DIR`，数据就在那个文件夹里。删完之后，把这个环境变量也删掉。

在这些文件夹中，删除下表列出的项目。只有文件夹里没有别的东西时，才删除文件夹本身。

你要删除的内容：

| 项目 | 内容 |
|---|---|
| `config.json` | 明文保存的设置和密钥：本地 Bearer 令牌、OAuth 客户端密钥、隧道令牌 |
| `policy.yaml` | 生效中的策略，包括你自己做的修改 |
| `oauth\store.json` | 已配对的远程客户端及其访问令牌和刷新令牌，明文保存 |
| `recipes\` | AI 保存的[配方](../guides/recipes.md)，每个配方一个文件 |
| `tsnet_state\` | 随包附带的 Tailscale 节点的登录状态 |
| `cf_quick_home\` | 仅在你用过 Cloudflare 快速隧道时存在 |
| `console-address.txt` | 本地控制台的地址，供第二次启动时查找 |
| `exports\`、`logs\`、`sandbox_share\` | 技能 ZIP（如果你在那里构建过）；HTTP 请求日志 `mcp-http.log`；一个空文件夹 |

如果想保留你对 `policy.yaml` 的修改，请先备份它。

## 6. 清理 Tailscale 或 Cloudflare

要做什么取决于服务器用过哪种隧道。在默认隧道模式 `auto` 下：如果当时已安装并运行着 Tailscale 客户端，服务器用的就是它；否则用的是随包附带的边车程序。如果你只用过 stdio 或 `--tunnel none`，跳过这一步。

| 隧道 | 要删除什么 |
|---|---|
| 随包附带的边车程序（`deskuse-tsfunnel.exe`） | 边车程序以一台独立机器的身份加入了你的 tailnet，名称为 `deskuse`（除非你改过 `tunnel.tsnet_hostname`）。请在 Tailscale 管理控制台中删除这台机器。如果你曾在本地的 DeskUse 控制台中使用过**切换 Tailscale 账号…**，边车程序可能加入过不止一个 tailnet：请检查你登录过的每个 Tailscale 账号。 |
| 你已安装的 Tailscale 客户端 | 没有额外的机器。**不要把你自己的电脑从 tailnet 中删除。** 如果 Funnel 仍然开着（例如程序崩溃之后），用 `tailscale funnel --https=443 off` 关掉它。 |
| Cloudflare 命名隧道 | 如果不再需要，在你的 Cloudflare 账号中删除这条隧道及其主机名。 |
| Cloudflare 快速隧道或 `--tunnel none` | 无需处理。 |

## 检查清单

- [ ] 所有 AI 客户端中都不再有 `deskuse`。
- [ ] 任务管理器中没有 `deskuse.exe` 或 `deskuse-tsfunnel.exe` 进程。
- [ ] `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下没有 `DeskUseRS` 值。
- [ ] 程序目录和数据目录都已删除。
- [ ] 如果用过 Chrome 扩展：`chrome://extensions` 中已没有“DeskUse Browser Bridge”，`%LOCALAPPDATA%\DeskUse` 下没有 `chrome-extension`、`chrome-host`、`chrome-bridge` 文件夹。
- [ ] Tailscale 管理控制台中没有名为 `deskuse` 的机器（使用边车程序的用户）。

## 相关页面

- [安装](../start/install.md)：文件放在哪里。
- [配置参考](../reference/config.md)
- [远程访问](../guides/remote-access.md)
