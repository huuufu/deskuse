---
title: "让 Gemini 应用连接本地电脑：桥接项目对比"
description: "gemini-local-bridge、WebAI2PC 等项目让 Gemini 应用连接本地电脑处理文件和命令，DeskUse 还能控制桌面。"
sidebar:
  label: "Gemini 应用桥接项目"
  order: 50
---

gemini-local-bridge、WebAI2PC 和 gemination 把 Gemini 应用连到本地电脑，让它能处理文件、运行命令；DeskUse 也能做到这些，还能控制 Windows 桌面本身（屏幕、鼠标和键盘），但它只支持 Windows，而且保存密钥的方式不如其中一些项目谨慎。

:::note[关于这份对比]
**最后核对：2026-12-03。** 每个项目的信息都来自它自己的 README 和 GitHub Releases 页面（链接见下文），均为当天读取。三个项目都创建于 2026 年 11 月，还很年轻，变化很快。DeskUse 的信息来自它的源代码。“未找到”指我们读了 README 没有看到，并不代表没有这项功能。
:::

## 这类项目做什么

Gemini 应用可以把你自己的 MCP 服务器作为**自定义应用**，按 HTTPS 地址调用。有一小批开源项目借此让 Gemini 访问电脑：一个本地服务器，一条为它提供公网 HTTPS 地址的隧道，再加上 OAuth 登录，确保只有你能连接。它们的区别在于服务器允许 Gemini 做什么。

- **[gemini-local-bridge](https://github.com/Abinanthan-CG/gemini-local-bridge)**：“A local-first, security-hardened Rust + Tauri v2 desktop & system-tray MCP server that connects the Google Gemini App directly to your Windows PC over Tailscale Funnel”（一个本地优先、经过安全加固的 Rust + Tauri v2 桌面及系统托盘 MCP 服务器，通过 Tailscale Funnel 把 Google Gemini 应用直接连到你的 Windows 电脑）。它有 16 个工具，涵盖工作区文件夹、下载、图片预览、允许列表内的命令和 Google Drive 同步。
- **[WebAI2PC](https://github.com/cosmosomo/WebAI2PC)**：一个“self-hosted remote MCP gateway connecting Gemini and ChatGPT to your local Windows, macOS, or Linux PC”（自托管的远程 MCP 网关，把 Gemini 和 ChatGPT 连到你本地的 Windows、macOS 或 Linux 电脑），有 16 个工作区工具，包括 Shell、Python 和 Office 编辑，并提供多种隧道选择。
- **[gemination](https://github.com/remorser58/gemination)**：一个韩语项目，把网页版 Gemini 连到 macOS、Windows 或 Linux 上的本地电脑，用于文件、搜索、Git、Shell 命令和后台进程，可以在它自己的界面里选择隧道。
- **DeskUse**：一个 Windows 上的 Computer Use（让 AI 操作电脑）MCP 服务器。除了文件、Shell 和文档，它还能看屏幕、操作应用程序。

## 逐项对比

| | gemini-local-bridge | WebAI2PC | gemination | DeskUse |
|---|---|---|---|---|
| 支持的平台 | Windows 10/11 x64 | Windows 10/11、macOS、Linux | macOS、Windows、Linux | 仅 Windows |
| 安装 | 从源码构建（Rust、Visual Studio Build Tools、WebView2）；没有 GitHub 发布版本 | 发布包 zip；Windows 版 zip 自带 Python 3.12；1 个发布版本（v1.2.2） | 用 Bun 1.4+ 从源码运行；1 个发布版本（v0.2.0） | GitHub Release 中的一个 `.exe`，没有代码签名 |
| 屏幕、鼠标和键盘 | 不在其工具列表中 | 未找到 | 未找到 | 支持：UI Automation、编号标记、OCR、点击、输入、快捷键 |
| 文件 | 限工作区文件夹内；访问文件夹以外需要你批准 | 限你允许访问的文件夹内 | 限工作区根目录内 | 你的账户能访问的任何位置；`allowed_roots` 可以限制写入；部分系统路径和自身路径始终拒绝 |
| 命令 | 只运行允许列表中的程序（`git`、`node`、`python` 等少数几个），没有 Shell，在 Job Object 中运行 | 无窗口运行 Shell 和 Python | Shell 命令和后台进程 | 在 Job Object 中运行的 PowerShell 和 cmd 会话；一份始终拒绝的破坏性命令清单 |
| Office 文档 | 不在其工具列表中 | 直接编辑 `.docx` 和 `.xlsx`；读取 PDF 和 PPTX | 未找到 | 读取 Excel、Word、PDF、CSV；新建 `.xlsx` 和 `.docx` |
| 隧道 | Tailscale Funnel，由你自行安装和开启 | 用 OpenSSH 连到 `srv.us`、Cloudflare（快速隧道、Workers、命名隧道），或你自己的服务器 | Tailscale Funnel、Cloudflare Quick Tunnel 或你自己的 HTTPS URL，在其界面中选择 | 随包附带的 Tailscale Funnel 边车程序（需要 Tailscale 账号）、已在运行的 Tailscale 客户端，或 `cloudflared` |
| 登录认证 | OAuth 2.1、PKCE、动态注册；配对后注册和授权会锁定，可按需重新开放 5 分钟 | OAuth 2.1、PKCE、RFC 8707 受众隔离；其 README 说明注册只接受来自 Google Gemini 和 ChatGPT 域名的重定向 URI | OAuth 2.1、PKCE、动态注册、RFC 8707 | OAuth 2.1、PKCE、动态注册，任何能访问该 URL 的人都可以注册（有速率限制）；不强制执行 OAuth 作用域 |
| 如何确认是你本人 | 6 位 PIN，只以 Argon2id 哈希形式保存；失败 5 次锁定 15 分钟 | 电脑上显示的同意码（其 README 描述了 4 位和 6 位 TOTP 两种形式） | 一次性的所有者批准码，以哈希形式保存 | 电脑上显示的 6 位配对码，10 分钟内有效，只能用一次，有速率限制，锁定时间逐次递增 |
| 磁盘上的密钥 | 用 Windows DPAPI 加密 | 令牌以 SHA-256 摘要保存 | 未检查 | 令牌和密钥以明文保存在数据目录中 |
| 审批 | Approvals 标签页，以及一个受 PIN 保护的移动端页面，用于批准工作区以外的访问 | 按文件夹设置 L1 到 L4 级别、按会话锁定文件夹、撤销快照和回收站文件夹 | 只读预设；JSONL 审计日志 | 高风险操作的审批提示**默认关闭**（`--strict-approvals`） |
| 其他客户端 | 没有文档说明 | 网页版 ChatGPT（Plus 和 Pro 上为只读工具）、本地 stdio 客户端 | 本地 stdio 客户端 | 本地 stdio 客户端；通过 HTTPS 连接的 ChatGPT 桌面应用和 claude.ai（未测试） |
| 出处 | [README](https://github.com/Abinanthan-CG/gemini-local-bridge) | [README](https://github.com/cosmosomo/WebAI2PC)、[Releases 页面](https://github.com/cosmosomo/WebAI2PC/releases) | [README](https://github.com/remorser58/gemination)、[Releases 页面](https://github.com/remorser58/gemination/releases) | 源代码 |

## 它们更强的地方

- **密钥和注册。** gemini-local-bridge 用 DPAPI 加密密钥，PIN 只保存哈希，并在 Gemini 完成配对后锁定客户端注册。WebAI2PC 只保存令牌的摘要。DeskUse 以明文保存令牌，注册保持开放，但有限制：所有注册合计每分钟最多 20 次；客户端表最多容纳 256 个客户端，新的注册只能挤掉从未完成配对的客户端。
- **限制访问范围。** 三个项目都把文件访问限制在工作区文件夹内。gemini-local-bridge 在 AI 访问文件夹以外的位置前会询问，并且只运行允许列表中的程序，没有 Shell。DeskUse 默认以你账户的全部权限执行操作。
- **隧道选择。** WebAI2PC 和 gemination 除了固定地址，还提供不需要账号的隧道（用 OpenSSH 连到 `srv.us`、Cloudflare Quick Tunnel）。DeskUse 默认需要 Tailscale 账号；它的 Cloudflare 快速隧道选项需要先安装 `cloudflared`，而且每次启动地址都会变。
- **Office 编辑。** WebAI2PC 能直接编辑已有的 Word 和 Excel 文件。DeskUse 只能新建文件。
- **平台。** WebAI2PC 和 gemination 也能在 macOS 和 Linux 上运行。
- **ChatGPT。** WebAI2PC 有网页版 ChatGPT 的说明文档，包括哪些套餐只能用只读工具。
- **针对真实端点的测试。** gemini-local-bridge 附带一个包含 31 项检查的验证脚本，针对你的公网 Funnel 地址运行，涵盖 OAuth 和配对。DeskUse 的仓库里有自动化测试，但没有记录过与 Gemini 应用的端到端运行。

## DeskUse 的不同之处

- **它能控制桌面。** 带编号标记的截图、UI Automation 树、离线 OCR，以及鼠标键盘输入，让 Gemini 能操作 Windows 应用程序，而不只是文件和命令。这一组里其他项目的 README 都没有列出这项能力。
- **隧道开箱即用。** Tailscale Funnel 边车程序随发布包附带，你不用安装 Tailscale 客户端。不过你仍然需要 Tailscale 账号、一次性登录，并开启 Funnel。
- **始终拒绝的规则和紧急停止。** 破坏性命令和受保护路径在任何模式下都会被拒绝；按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 后，服务器会拒绝除状态检查以外的一切操作（如果这个快捷键被其他程序占用，则只在 AI 工作期间有效）。这些规则是文本模式匹配，不是沙箱。

## 影响所有桥接项目的未决问题

- **谁能使用 Gemini 应用的自定义应用。** Google 按国家/地区、年龄、账号类型和语言限制这项功能。这一点适用于本页的每一个项目。当前条件见 [Gemini 应用页面](../clients/gemini-app.md)。
- **图片。** gemini-local-bridge 的 README 说，Gemini 应用“currently strips binary MCP image blocks (passing only text metadata to the model)”（目前会去掉二进制的 MCP 图片块，只把文本元数据传给模型），并通过以 base64 文本发送小尺寸 JPEG 来绕过。我们没有核实这一点。如果属实，Gemini 能看到 DeskUse 的元素列表和 OCR 文本，但看不到截图。
- **刷新令牌。** gemini-local-bridge 不轮换刷新令牌：它的 README 把“non-rotating refresh tokens”（不轮换的刷新令牌）列为其验证脚本检查的项目之一。DeskUse 每次刷新都会签发新的刷新令牌。这是否影响 Gemini 应用的自定义应用连接，尚未测试；见[远程认证](../concepts/remote-auth.md)。

## 怎么选

以下情况，选一个文件和命令类的桥接项目：

- Gemini 只需要处理文件、代码和命令；
- 你希望 AI 默认被限制在一个工作区文件夹内；
- 你想要加密保存的密钥（gemini-local-bridge）或不需要账号的隧道（WebAI2PC、gemination）；
- 你用的是 macOS 或 Linux（WebAI2PC、gemination）。

以下情况，选 DeskUse：

- Gemini 需要通过屏幕操作 Windows 应用程序；
- 你还想让本地编程智能体通过 stdio 使用同一个服务器；
- 你能接受它只支持 Windows、以明文保存令牌，并且除非用 `--strict-approvals` 启动，否则高风险操作会无需确认直接执行。

## 相关页面

- [全部对比](./index.md)
- [用 Gemini 应用控制 Windows 电脑](../clients/gemini-app.md)
- [通过 Tailscale Funnel 远程访问](../guides/remote-access.md)
- [内置 Computer Use 与 MCP 服务器对比](./built-in-computer-use.md)
