---
title: "DeskUse 与 Windows-MCP 对比"
description: "Windows MCP 对比：DeskUse 和 Windows-MCP 的运行时、读屏、远程访问、安全模型与成熟度，也写明对方强项。"
sidebar:
  label: "对比 Windows-MCP"
  order: 10
---

Windows-MCP 和 DeskUse 都是开源 MCP 服务器，都能让 AI 客户端操作 Windows 电脑。Windows-MCP 是成熟且用户众多的 Python 服务器；DeskUse 是一个新的原生 Windows 程序，多了编号标记、离线 OCR，以及内置的获取公网 HTTPS 地址的途径。

:::note[关于这份对比]
**最后核对：2026-12-03。** Windows-MCP 的信息来自它的 [README](https://github.com/CursorTouch/Windows-MCP)、[Releases 页面](https://github.com/CursorTouch/Windows-MCP/releases)、[Claude 连接器页面](https://claude.com/connectors/windows-mcp)和 [MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers?search=windows-mcp)，均为当天读取。DeskUse 的信息来自 2.2.0 版的源代码。“未找到”指我们读了 README 没有看到，并不代表没有这项功能。欢迎通过 issue 指正。
:::

## 概要

- **Windows-MCP** 用户群庞大，已列入 Claude 的连接器目录，在 PyPI 和 MCP Registry 上都有包，README 记录了大量实际使用中遇到的边界情况。它需要 Python 3.14 和 `uv`。
- **DeskUse** 是原生程序，无需安装运行时；它在截图上画编号标记，必要时改用 Windows OCR，还能为你的电脑提供公网 HTTPS 地址，并为云端 AI 应用提供 OAuth 登录。它是新项目，还没有用户群，所有客户端配置都没有做过端到端测试。
- 两者都只支持 Windows，都以你账户的权限执行操作。两者都不是沙箱。

## 逐项对比

| | Windows-MCP | DeskUse | Windows-MCP 的出处 |
|---|---|---|---|
| 许可证 | MIT | MIT | README |
| 支持的平台 | Windows 10 和 11 | 仅 Windows；在 Windows 11 上开发，Windows 10 未测试 | README |
| 需要安装什么 | Python 3.14+ 和 `uv`；用 `uvx windows-mcp serve` 运行。README 提醒，首次启动安装依赖时可能要等一两分钟。 | GitHub Release 中的一个 `.exe`；内置隧道使用随包附带的第二个 `.exe` | README “Installation” |
| 传输方式 | stdio、SSE、Streamable HTTP | stdio、Streamable HTTP（没有 SSE 流） | README “Transport Options” |
| 远程登录认证 | Bearer 密钥、IP 允许列表、使用你自己证书的 TLS、OAuth 2.0 + PKCE（客户端需预先配置）；关闭了动态注册；重定向 URI 必须是环回地址 | OAuth 2.1，支持动态客户端注册、PKCE 和显示在电脑上的 6 位配对码；不强制执行 OAuth 作用域，令牌未加密存储 | README “Security & Access Control” |
| 公网 HTTPS 地址 | 未找到（网络通路需要你自己解决） | 内置，通过随包附带的 Tailscale Funnel 边车程序（需要 Tailscale 账号），或 Cloudflare `cloudflared` | README |
| 读取屏幕 | 带元素 ID 的 UI Automation 树（`Snapshot`）、可选的截图（`use_vision`）、`Screenshot` 工具、面向浏览器的 DOM 模式 | 前台窗口或目标窗口的 UI Automation 列表（最多 120 个元素），外加一张截图；也可以直接用名称指定控件；还能读取窗口中的文字（`read`） | README “MCP Tools” |
| 截图上的编号标记 | 未核实 | 支持 | README |
| OCR | 未找到 | UI Automation 找到的元素很少时使用 Windows OCR；仅限已安装的语言 | README |
| 鼠标和键盘 | 支持 | 支持；点击元素和输入时优先尝试 UI Automation 的控件模式；可以[在你窗口后面的窗口里工作](../guides/work-in-background.md)，不占用鼠标和键盘，但有限制 | README |
| Shell 和文件 | `PowerShell` 和 `FileSystem` 工具 | PowerShell 和 cmd 会话；文件读取、写入、编辑、列出、搜索 | README |
| Office 文档 | 未找到 | 读取 Excel、Word、PDF 和 CSV；新建 `.xlsx` 和 `.docx` 文件（不编辑已有文件） | README |
| 浏览器 | 基于 UI Automation 的 DOM 模式，支持 Chrome、Edge 和 Firefox；`Scrape` 工具 | 通过 Chrome DevTools Protocol 操作标签页、导航和读取页面文本，仅限你自己用调试端口启动的 Chrome；普通 HTTP 抓取 | README |
| 其他工具 | Registry、Notification、Process、Clipboard、multi-select 和 multi-edit 工具 | 剪贴板、进程列表、窗口控制 | README |
| 工具数量 | 列出 21 个工具；用 `--tools` 或 `--exclude-tools` 选择 | 默认 1 个统一工具（`deskuse`），加 `--full-tools` 为 41 个；可在配置中关闭工具组 | README “Tool Selection” |
| 执行前询问 | 每次 AI 开始一段新的控制前，弹出带倒计时的同意对话框：**Allow now** 或 **Deny**；倒计时无人应答则开始控制，设为 `0` 可关闭该提示。门控策略（`relaxed`、`balanced`、`strict`）决定哪些工具需要取得桌面控制权。 | 高风险操作的审批提示**默认关闭**；用 `--strict-approvals` 开启，60 秒内没有答复则拒绝 | README “Desktop control” |
| 始终拒绝的规则 | 工具的允许列表和排除列表；`Scrape` 中的 SSRF 检查 | 基于模式匹配的破坏性命令和受保护路径清单，编辑策略文件也无法删除；不是沙箱 | README |
| 收回控制权 | 移动鼠标或按 `Ctrl+Alt+Shift+Backspace` 会把桌面交还给你；无输入 10 秒后（可配置）AI 可能再次接手 | AI 执行输入操作期间出现物理输入，这个操作就会结束；无输入 10 秒后（可配置），或者你在屏幕上的状态条、控制台或托盘里按下**恢复**后，AI 继续。30 秒内再次打断，AI 就会一直等到你按**恢复** | README “Desktop control” |
| 停止 | 接管快捷键或移动鼠标；README 提到，接管后已在运行的 PowerShell 命令或应用启动可能会继续 | 紧急停止快捷键 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>，另有状态条里的按钮，HTTP 模式下还有控制台和托盘里的按钮；如果其他程序占用了这个组合键，快捷键只在 AI 工作期间有效 | README |
| 敏感数据 | 未找到 | 在截图中遮蔽密码管理器窗口；在观测中遮蔽密码框，UI Automation 及时响应时，操作后的截图中也会遮蔽；拒绝点击密码框，拒绝向调用指定的密码框输入，也拒绝在密码框拥有键盘焦点时进行未指定目标的输入；对文本中已知格式的密钥做脱敏；其他像素不做扫描 | README |
| 遥测 | 匿名使用遥测默认开启；用 `ANONYMIZED_TELEMETRY=false` 关闭。README 说明不收集个人信息、工具参数或输出。 | 在源码中没有找到它自己的遥测、崩溃报告或更新检查（2026-12-03 审计）。随附的 Tailscale 辅助程序只要运行，就会把 Tailscale 自己的客户端日志上传给 Tailscale；启动时不加 `--stdio` 或 `--tunnel none`，就可能启动它。 | README “Telemetry” |
| 文档覆盖的客户端 | Claude Desktop（包括 Microsoft Store 版）、Claude Code（包括 WSL）、Codex、Gemini CLI、Perplexity Desktop、Qwen Code、Autohand Code | Claude Code、Claude Desktop 和 claude.ai、Cursor、VS Code、Codex 和 ChatGPT 桌面应用、Gemini CLI、Antigravity、Cline、Gemini 应用；全部据厂商文档推导，都没有做过端到端测试 | README “Installation” |
| 获取渠道 | PyPI、MCP Registry、Claude 的连接器目录 | 仅 GitHub Releases | README；MCP Registry；连接器页面 |
| 代码签名 | 不适用（由 `uv` 运行的 Python 包） | `.exe` 没有代码签名；SmartScreen 会警告 | |
| 过往记录 | 仓库创建于 2025-05；首个 GitHub 发布版本在 2025-06；共 21 个发布版本，最新为 2026-12-02 的 v0.9.1 | 新项目；首个 GitHub 发布版本 2.0.0 在 2026-12-07 | GitHub |

## Windows-MCP 更强的地方

- **用户和过往记录。** 它是成熟且用户众多的 Windows MCP 服务器，有 Discord 社区和外部贡献者，自 2025-06 起持续在 GitHub 上发布版本（仓库本身创建于 2025-05）。它的客户端说明来自真实使用，包括 Codex 和 Claude Code 启动超时之类问题的变通办法。DeskUse 覆盖的客户端更多，但每一份配置都是据厂商文档推导的，未测试，而且它还没有用户群。
- **分发渠道。** 可以用 `uvx windows-mcp` 安装，能在 MCP Registry 里找到，也能从 Claude 的连接器目录添加。DeskUse 需要手动下载。
- **边界情况都处理过，也写进了文档。** README 涵盖 Microsoft Store 版 Claude Desktop、WSL 下的 Claude Code、本地化的开始菜单名称、UI Automation 超时和针对会卡死的应用按进程排除、通过 IAccessible2 支持 Firefox、显示器和 DPI 清单，以及在 XAML 外壳界面上拖拽的局限。一个新项目大多还没遇到过这些情况。
- **多语言。** README 有 10 种语言版本，工具描述和屏幕上的提示可以跟随 Windows 显示语言。DeskUse 的控制台、授权页面和托盘可以显示英语、简体中文或日语（用 `--lang` 或在 `config.json` 中设置，否则跟随 Windows 显示语言），文档网站也是这三种语言；README 有八种语言版本。
- **控制前先征得同意。** 每次 AI 开始一段新的控制前都会弹出对话框。DeskUse 默认不显示任何提示。
- **HTTP 默认设置。** 其 README 说明默认不发送 CORS 头，并校验 Host 头。DeskUse 的 OAuth 令牌端点和注册端点会发送 `Access-Control-Allow-Origin: *`。
- **坦率说明自身限制。** README 写明它的接管是“best-effort, not a security boundary”（尽力而为，不是安全边界），门控策略关注的是“desktop interference, not permissions or data safety”（对桌面的干扰，而不是权限或数据安全）。

## DeskUse 的不同之处

每一点都附上它的限制。

- **无需安装运行时。** 一个原生程序；不需要 Python、`uv` 或 Node.js。内置隧道使用随包附带的第二个程序，而且程序都没有代码签名。
- **编号标记和 OCR。** 截图上每个元素都有编号，服务器在点击前会确认该元素仍然存在。OCR 能照顾到 UI Automation 数据很少的应用，但只识别你的 Windows 用户已安装的语言。
- **面向云端 AI 应用。** Streamable HTTP、带客户端注册和配对码的 OAuth 2.1 服务器，以及随包附带的获取公网 `*.ts.net` 地址的途径。Gemini 应用的自定义应用需要的正是这些。它需要 Tailscale 账号，Gemini 应用对谁能添加自定义应用有限制（见 [Gemini 应用页面](../clients/gemini-app.md)），而且目前还没有记录过与任何客户端的端到端测试。
- **看得见它在做什么。** 第二个指针、发光的屏幕边缘和状态条会显示 AI 在桌面上做的事。Shell 和文件操作不会显示在那里。
- **始终拒绝的规则。** 格式化磁盘、用文件工具向 `C:\Windows` 写入以及类似的命令，在任何模式下都会被拒绝。这些是文本模式检查，不是沙箱；其他高风险操作的审批提示默认关闭。[安全模型](../concepts/security-model.md)列出了默认行为。
- **不装 Office 也能处理文档。** 读取 Excel、Word、PDF 和 CSV；新建 `.xlsx` 和 `.docx` 文件。不编辑已有文档。
- **默认只有一个工具。** 客户端只看到一个 `deskuse` 工具，工具列表很短。希望每个操作对应一个工具的客户端可以用 `--full-tools`。

## 以下情况选 Windows-MCP

- 你想要一个成熟、用户众多、过往记录长并有社区支持的项目；
- 你想从 PyPI、MCP Registry 或 Claude 的连接器目录安装；
- 你用的是 Microsoft Store 版 Claude Desktop、WSL 下的 Claude Code、Perplexity Desktop 或 Qwen Code，它的 README 对这些都有说明；
- 你希望 AI 接管桌面前先弹出同意提示；
- 你需要 SSE 传输、IP 允许列表、注册表访问或 Windows 弹窗通知；
- 你的环境里本来就有 Python 和 `uv`。

## 以下情况选 DeskUse

- 你不想安装 Python 或其他运行时，并且能接受未签名的可执行文件；
- 你想要截图上的编号标记，并需要用 OCR 处理 UI Automation 数据很少的应用；
- 你想让云端 AI 应用（例如 Gemini 应用，前提是你的账号符合条件；或者 claude.ai）通过 HTTPS、OAuth 和配对码访问你的电脑，而不必自己搭隧道；
- 你想通过同一个服务器读取 Excel、Word 和 PDF 文件，或新建 `.xlsx` 和 `.docx` 文件；
- 你愿意试用新项目，并反馈哪些功能可用。

无论选哪个，都请先在一台可以放心折腾的电脑或账号上测试。

## 相关页面

- [全部对比](./index.md)
- [内置 Computer Use 与 MCP 服务器对比](./built-in-computer-use.md)
- [跨平台工具](./cross-platform-tools.md)
- [Windows 上的 Computer Use 是什么？](../concepts/computer-use.md)
