---
title: "在 Windows 上安装 DeskUse：下载、校验、运行"
description: "如何下载 Windows 版 DeskUse 发布包、校验 SHA-256 哈希值、通过 SmartScreen 警告，并选好存放位置。"
sidebar:
  label: "安装"
  order: 30
---

安装 DeskUse 的方法：从项目的 GitHub 发布页下载 Windows 版 zip，用公布的 SHA-256 校验值核对，然后解压到一个普通文件夹，例如 `C:\Tools\deskuse`。没有安装程序，也不需要安装运行时。

要在同一台电脑上的 AI 客户端中使用它，只需再运行一条命令。不带名称时，它会列出找到的客户端；带上名称，例如 `connect cursor`，就会把 DeskUse 加进那个客户端（[详情](../reference/cli.md#connect)）：

```powershell
C:\Tools\deskuse\deskuse.exe connect
```

## 系统要求

| 要求 | 说明 |
|---|---|
| Windows | 在 Windows 11 上开发。程序不检查 Windows 版本，Windows 10 未测试。 |
| 管理员权限 | 不需要，开机自启动也不需要（它写的是当前用户的注册表项）。以普通用户身份运行更安全：AI 运行的一切都和服务器拥有同样的权限。 |
| 运行时 | 无。不需要 Python、Node.js 或 .NET。Shell 操作使用 Windows 自带的 PowerShell 和 cmd。 |
| 桌面会话 | 截屏需要一个已解锁的交互式桌面。屏幕锁定时会失败，报错 `Windows gave no picture of the screen (…)`。 |
| 可选 | 使用内置公网 HTTPS 地址需要 Tailscale 账号；使用 Cloudflare 隧道需要 `cloudflared`；使用 Chrome 工具需要以远程调试端口启动的 Chrome。 |

## zip 里有什么

所有界面语言共用同一个发布包 zip，文件名为 `DeskUse-v<version>-win64-universal.zip`。2.2.0 版的 zip 中包含以下文件。如果 Releases 页面是空的，说明还没有发布过任何版本；这份清单来自发布构建脚本和发布工作流。

| 文件 | 作用 |
|---|---|
| `deskuse.exe` | MCP 服务器兼命令行工具。AI 客户端启动的就是这个程序。 |
| `deskuse-tsfunnel.exe` | 随包附带的 Tailscale Funnel 边车程序。只在使用内置公网 HTTPS 地址时用到；本机 stdio 用法不需要它。请把它和 `deskuse.exe` 放在一起。 |
| `start-deskuse.bat` | 在命令行窗口中启动服务器并打开本地控制台（`serve --open-ui`）。 |
| `start-deskuse-tray.vbs` | 同上，但不显示命令行窗口：服务器在托盘中运行。 |
| `start-deskuse-autostart.vbs` | 在托盘中静默启动服务器（`serve --silent`）。开机自启动用的就是它。 |
| `policy.sample.yaml` | 内置默认策略的副本，供参考。实际生效的策略会在数据目录中创建。 |
| `deskuse-computer-use.zip` | 给 Gemini 应用用的可选技能。见[添加 DeskUse 技能](../guides/gemini-skill.md)。 |
| `SHA256SUMS.txt` | zip 内程序、脚本、技能和说明文件的校验值。 |
| `README_EN.txt`、`README_JA.txt`、`README_ZH.txt` | 同一份简短说明的英文、日文和简体中文版本。 |
| `LICENSE.txt`、`THIRD-PARTY-LICENSES-rust.txt`、`THIRD-PARTY-LICENSES-go.txt` | 许可证和第三方声明。 |

## 校验下载的文件

发布工作流会为每个版本发布两种校验手段：列出该版本全部文件的 `SHA256SUMS` 文件，以及 GitHub 为 zip、MCP Bundle（`.mcpb`）和两个 `.exe` 文件生成的构建证明（build attestation）。

### 校验 SHA-256 哈希值

1. 从 [Releases 页面](https://github.com/huuufu/deskuse/releases)上的最新版本里，把 Windows 版 zip 和 `SHA256SUMS` 下载到同一个文件夹。如果 Releases 页面是空的，说明第一个版本还没有发布，请改为[从源码构建](../guides/build-from-source.md)。
2. 在 PowerShell 中输出 zip 的哈希值（把 `<release zip>` 换成实际文件名）：

   ```powershell
   Get-FileHash -Algorithm SHA256 '.\<release zip>'
   ```

3. 用文本编辑器打开 `SHA256SUMS`，找到以该 zip 文件名结尾的那一行。行首那串长值必须和 PowerShell 输出的 `Hash` 一致。不用管大小写：`Get-FileHash` 输出大写字母，`SHA256SUMS` 用的是小写字母。

如果两个值不一致，请删除下载的文件，不要运行。

解压之后，可以用 `SHA256SUMS.txt` 以同样的方法校验单个文件，例如 `Get-FileHash -Algorithm SHA256 C:\Tools\deskuse\deskuse.exe`。

### 校验构建证明

对于由 GitHub Actions 构建的发布版本，GitHub 会保存一份签名记录，说明每个文件是由哪个工作流构建的。装好 [GitHub CLI](https://cli.github.com/) 后运行：

```powershell
gh attestation verify '.\<release zip>' --repo huuufu/deskuse
gh attestation verify C:\Tools\deskuse\deskuse.exe --repo huuufu/deskuse
```

校验通过，说明这个文件是项目的发布工作流从该仓库构建出来的。它并不能说明程序是安全的。

## 程序没有签名

`deskuse.exe` 和 `deskuse-tsfunnel.exe` 没有做代码签名。第一次运行时，Windows SmartScreen 可能会显示“Windows 已保护你的电脑”；在开启了智能应用控制的电脑上，Windows 可能会直接阻止它们运行。请先校验下载的文件，再按照[“Windows 已保护你的电脑”：运行未签名的程序](../help/smartscreen.md)操作。

## 文件放在哪里

DeskUse 把程序和数据放在两个不同的地方。

| 文件夹 | 里面有什么 | 谁来写入 |
|---|---|---|
| 程序目录，例如 `C:\Tools\deskuse` | zip 里的文件 | 你。服务器不会往这里写东西。 |
| 数据目录，默认为 `%LOCALAPPDATA%\DeskUse` | `config.json`（设置和密钥，明文保存）、`policy.yaml`（生效中的策略）、`oauth\store.json`（远程客户端及其令牌，明文保存）、`tsnet_state\`（随包附带的 Tailscale 节点的登录状态），以及 `exports\`、`logs\` 和 `sandbox_share\`；之后还可能有 `recipes\`，以及保存本地控制台地址的 `console-address.txt` | 服务器，首次启动时创建 |

- 不要把程序解压到数据目录里。服务器会保护这个目录不让 AI 碰，而且里面存着密钥。
- 把数据目录当作机密对待。不要把它同步到云盘，也不要附在 issue 里。
- 如果想换一个数据目录，可以用 `--config <path>\config.json` 启动服务器（数据就会放在那个文件旁边），或者设置环境变量 `DESKUSE_DATA_DIR`。
- 数据目录和 `config.json` 不存在时，`serve` 会创建它们。`connect`、`doctor` 和 `tools` 不会。

[配置参考](../reference/config.md)介绍了每一项设置。

## 启动方式

| 方式 | 运行的是什么 | 适用场景 |
|---|---|---|
| 双击 `deskuse.exe`（或 `start-deskuse.bat`） | 在命令行窗口中运行 `serve --open-ui`：HTTP 服务器监听 `127.0.0.1:18765`，显示托盘图标，在浏览器中打开本地控制台，隧道模式为 `auto` | Gemini 应用等远程客户端 |
| `start-deskuse-tray.vbs` | 同上，但没有命令行窗口 | 同上，在托盘中运行 |
| `C:\Tools\deskuse\deskuse.exe serve --tunnel none --open-ui` | HTTP 服务器、托盘和控制台，不开隧道 | 在本机使用 HTTP，不向互联网暴露任何东西 |
| `deskuse.exe serve --stdio` | 由你的 AI 客户端启动，而不是你。没有 HTTP 服务器、托盘、控制台或隧道。 | Claude Code、Cursor、Codex 等本机客户端。用 `deskuse.exe connect` 配置，见[快速开始](./quickstart.md)。 |

每份配置只会运行一个 HTTP 服务器：用同一个配置文件（默认是数据目录里的那个）再启动一个副本时，它会打开正在运行的那个副本的控制台，然后自行退出。要停止 HTTP 服务器，请在托盘菜单中选择**退出 DeskUse**，或在它的命令行窗口中按 <kbd>Ctrl</kbd>+<kbd>C</kbd>。

控制台、托盘菜单和审批对话框跟随 Windows 显示语言：英文、简体中文或日文，其他语言一律显示英文。启动时加上 `--lang en`、`--lang zh-CN` 或 `--lang ja` 可以指定语言，也可以用 `deskuse.exe config --language <tag>` 保存这个选择。控制台页面上的语言切换只改变网页的语言，而且只在那个浏览器里生效。

![DeskUse 控制台的“连接”页面：一行提示正在等待你的客户端，三个选项用于选择客户端在哪里运行，Gemini 应用的操作步骤，旁边是 MCP 地址和配对码。顶部的状态条上有“暂停”和“停止”按钮。](../../../../assets/docs/start/console-ready-zh-CN.webp)

*公网地址就绪后的控制台。页面是真实的，地址和配对码是演示用的。*

### 首次启动时隧道模式 `auto` 会做什么

双击程序启动时使用隧道模式 `auto`。它会按顺序选用第一个符合条件的方案：

| 你的电脑 | `auto` 会怎么做 |
|---|---|
| `config.json` 中设置了 Cloudflare 命名隧道的令牌 | 启动这个 Cloudflare 隧道。 |
| 已安装并正在运行 Tailscale 客户端 | 打开这个客户端在 443 端口上的 Funnel 并指向服务器，这样就能通过你这台机器自己的 `*.ts.net` 地址访问服务器。如果 Funnel 是服务器打开的，服务器正常退出时会把它关掉。 |
| 程序旁边有 `deskuse-tsfunnel.exe`（通常情况） | 启动随包附带的边车程序。首次启动时，在你登录 Tailscale 并启用 Funnel 之前，不会有任何东西对外公开；控制台会为每一步提供一个链接，默认还会在浏览器中打开登录页面。之后再启动时，会沿用保存下来的登录信息，自动重新公开这个地址。 |
| 已安装 Tailscale 客户端，但没有运行 | 使用这个客户端，并提示它需要登录。 |
| 以上都不符合 | 尝试 Cloudflare 快速隧道，这需要安装 `cloudflared`。 |

通过隧道访问时，`/mcp` 需要 OAuth 令牌，新客户端只有输入你电脑上显示的 6 位配对码才能拿到令牌。本地控制台只响应来自本机的直接请求：经由随包附带的 Tailscale 边车程序转发的请求会被全部拒绝；至于经由已安装的 Tailscale 客户端的 Funnel 或 Cloudflare 隧道转发的请求是否同样会被拒绝，尚未测试（[详情](../guides/remote-access.md#what-gets-exposed)）。如果你只用本机客户端，请用 `--tunnel none` 启动，或者运行 `C:\Tools\deskuse\deskuse.exe config --tunnel-mode none` 把它设为默认值。[远程访问](../guides/remote-access.md)介绍了各种隧道。

## 更新

1. 停止服务器（在托盘菜单中选择**退出 DeskUse**；stdio 方式则关闭 AI 客户端）。如果你使用 [Chrome 扩展](../guides/chrome-extension.md)，请把 Chrome 也关掉：Chrome 开着的时候会一直运行 `deskuse.exe`，而 Windows 无法替换正在运行的程序。
2. 下载并校验新版本。
3. 用新文件替换程序目录中的文件。
4. 如果你使用 Chrome 扩展，运行一次 `deskuse.exe chrome-install`，再打开 Chrome。如果你使用 [Gemini 应用的技能](../guides/gemini-skill.md)，请上传新的技能文件。

你的设置、策略和已配对的客户端都保存在数据目录中，不受影响。

旧版本会忽略它不认识的设置。退回 2.1.1 后，**只看不动**不再生效，而且那个版本的 `config` 命令会把这类设置从 `config.json` 中删掉。退回之前，请先备份这个文件。

如果你把程序挪到了别的文件夹，所有会启动它的地方记录的仍是旧路径。请用新文件夹里的 `deskuse.exe` 重新运行下面的命令；如果你用了 `--config` 选项，请带上同样的选项：

- `connect` 加上你的 AI 客户端的名称；
- `autostart --enable`，如果你开启了开机自启动；
- `chrome-install`，如果你使用 [Chrome 扩展](../guides/chrome-extension.md)。

要移除 DeskUse，见[卸载并删除全部数据](../help/uninstall.md)。

## 包管理器

没有安装程序，DeskUse 目前也还不能从 winget、Scoop、Chocolatey、crates.io 或 MCP Registry 获取。发布工作流会把 winget 和 Scoop 的清单、一条 MCP Registry 条目和一个 MCP Bundle（`.mcpb`）作为发布文件准备好，但它们都还没有提交到任何地方，这个 Bundle 也还没有在任何客户端上测试过。请下载发布包 zip。
