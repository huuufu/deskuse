---
title: "Windows 上的 Computer Use 工具对比：开源 MCP 服务器与内置方案"
description: "Computer Use 开源方案对比：DeskUse 与 Windows-MCP、clawdcursor、Desktop Commander、agent-desktop 及 AI 应用内置功能的功能表，附核对日期。"
sidebar:
  label: "概览"
  order: 0
---

在 Windows 上做 Computer Use（让 AI 操作电脑），Windows-MCP 是成熟的开源 MCP 服务器；clawdcursor、agent-desktop 和 Cua Driver 还支持 macOS 和 Linux；Claude Desktop 和 ChatGPT 桌面应用则自带这项功能。DeskUse 是一个新的、只支持 Windows 的替代方案，适合想用一个原生程序服务多个 AI 客户端（包括通过 HTTPS 连接的云端应用）的人。

## 怎么看这一页

- **最后核对：2026-12-03。** 关于其他项目的每一条信息，都来自该项目当天的 README 或厂商页面，出处链接列在表格下方。这些项目变化很快，以链接页面为准。
- **DeskUse 这一列**来自它的源代码，包括它的限制。
- “**未找到**”指我们读了该项目的 README，没有看到这项功能，并不代表它没有。
- “**未核实**”指我们无法判断。
- 欢迎各项目的维护者通过 issue 指正。我们会更新表格和日期。

## 面向 Windows 的开源 Computer Use MCP 服务器

| | DeskUse | [Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | [clawdcursor](https://github.com/AmrDab/clawdcursor) | [Desktop Commander](https://github.com/wonderwhy-er/DesktopCommanderMCP) | [agent-desktop](https://github.com/vercel-labs/agent-desktop) |
|---|---|---|---|---|---|
| 支持的平台 | 仅 Windows | Windows 10 和 11 | Windows、macOS、Linux | Windows、macOS、Linux | macOS、Windows、Linux |
| 需要安装的运行时 | 无：原生 `.exe`；内置隧道使用随包附带的第二个 `.exe` | Python 3.14+ 和 `uv` | Node.js 20+，或用于 Claude Desktop 的 `.mcpb` 扩展 | Node.js，或 Docker | 带原生二进制文件的 npm 包，或 Releases 页面里的原生压缩包 |
| 鼠标和键盘 | 支持 | 支持 | 支持 | 未找到 | 支持 |
| 读取 UI Automation（无障碍）树 | 支持，限前台窗口或目标窗口，最多 120 个元素；也可以按元素名称操作 | 支持 | 支持 | 未找到 | 支持 |
| 截图上的编号标记 | 支持 | 未核实 | 未找到（按元素名称操作） | 未找到 | 未找到（用 JSON 中的元素引用） |
| 离线 OCR | 支持，Windows OCR，仅限已安装的语言 | 未找到 | 支持 | 未找到 | 未找到 |
| Shell | 支持 | `PowerShell` 工具 | 不在其工具列表中 | 支持 | 不在其命令列表中 |
| 文件 | 读取、写入、编辑、列出、搜索 | `FileSystem` 工具 | 不在其工具列表中 | 支持 | 不在其命令列表中 |
| 不装 Office 处理 Excel / Word / PDF | 三种都能读取；可新建 `.xlsx` 和 `.docx`；不能编辑已有文件 | 未找到 | 未找到 | 可读取、写入和编辑 Excel 与 Word；可读取、创建和修改 PDF | 未找到 |
| 已登录的浏览器 | 通过 CDP 操作标签页、导航、读取页面文本，限你自己用调试端口启动的 Chrome | 通过 UI Automation 的 DOM 模式 | 通过 Playwright 使用它自己的 Chrome 或 Edge 配置文件；通过无障碍树读取你自己的浏览器 | 未找到 | 未核实 |
| 远程传输方式 | Streamable HTTP | stdio、SSE、Streamable HTTP | `127.0.0.1` 上的 HTTP，使用 Bearer 令牌 | 通过其托管的 Remote MCP 服务 | stdio |
| 远程客户端的 OAuth | OAuth 2.1、客户端注册、PKCE、配对码；不强制执行 OAuth 作用域 | OAuth 2.0 + PKCE；关闭了客户端注册，客户端需预先配置 | 未找到 | 通过托管服务 | 未找到 |
| 内置公网 HTTPS 地址 | 有，通过随包附带的 Tailscale Funnel 边车程序；需要 Tailscale 账号 | 未找到 | 未找到 | 托管中继 | 未找到 |
| 高风险操作前先询问 | **默认关闭**；`--strict-approvals` 为一份高风险操作清单开启提示（仅限 HTTP 模式） | 每次 AI 开始控制前有同意倒计时；倒计时无人应答则开始控制 | 没有策略引擎；一次性同意；可选开启确认模式，在发送、删除、付款或关闭之前先确认 | 未找到 | 未找到 |
| 始终拒绝的规则 | 基于模式匹配的破坏性命令和受保护路径清单；不是沙箱 | 工具的允许列表和排除列表 | 少数会锁定电脑或结束会话的按键；不向 AI 助手窗口输入 | 命令黑名单和允许目录；其 README 说明两者都可以被绕过 | 未找到 |
| 停止方式 | 紧急停止快捷键；控制权在你手里时，屏幕上的状态条有按钮；HTTP 模式下还有控制台和托盘里的按钮 | 接管快捷键或移动鼠标 | 屏幕上浮动小条里的停止按钮和暂停；`clawdcursor stop` | 未找到 | 未找到 |
| 你使用鼠标或键盘时 | 结束 AI 的输入操作；你空闲 10 秒后（可配置），或者你按下**恢复**后，AI 继续 | 把桌面交还给你；空闲 10 秒后 AI 可能再次接手 | 在 Windows 和 macOS 上，等你空闲 1 秒后继续 | 不适用（未找到 GUI 控制功能） | 未找到；默认不经过物理输入执行操作 |
| 敏感数据 | 遮蔽密码管理器窗口；在观测中遮蔽密码框，UI Automation 及时响应时，操作后的截图中也会遮蔽；对文本中已知格式的密钥做脱敏；不扫描像素 | 未找到 | 从不返回密码框的值 | 未找到 | 其 README 提醒输出中可能含有桌面上的私人内容 |
| 遥测 | 源码中未找到它自己的遥测（2026-12-03）；随附的 Tailscale 辅助程序只要运行，就会上传 Tailscale 的客户端日志 | 匿名使用数据，默认开启，可选择关闭 | 匿名错误报告，默认开启，可选择关闭 | 假名化数据，可选择关闭 | 未找到 |
| Windows 程序的代码签名 | **没有** | 不适用（Python 包） | 不适用（npm 包） | 不适用（npm 包） | 未核实 |
| 是否收录于 MCP Registry | 否 | 是 | 是 | 是 | 搜索未找到 |
| 过往记录 | 新项目，没有发布历史 | 自 2025-06 起发布 21 个版本；已列入 Claude 的连接器目录 | 自 2026-04 起发布 57 个版本 | 自 2025-03 起发布 46 个版本 | 52 个版本；Vercel Labs 的产品 |

出处，均于 2026-12-03 读取：各项目链接仓库中的 README 和 Releases 页面；[MCP Registry](https://registry.modelcontextprotocol.io/) 的搜索 API；[Windows-MCP 的连接器页面](https://claude.com/connectors/windows-mcp)。DeskUse：2.2.0 版的源代码。

## AI 应用内置的 Computer Use

| | Claude Desktop | ChatGPT 桌面应用（Codex） | Gemini 应用 |
|---|---|---|---|
| Windows | 支持 | 支持，仅限前台 | 不支持；仅限 Mac |
| 谁能用 | Pro、Max 和 Ultra；Team 和 Enterprise 为 beta | ChatGPT Work 和 Codex，限支持的地区 | 美国、年满 18 岁、个人账号，订阅 Google AI Plus、Pro 或 Ultra |
| 权限模式 | 按应用逐个询问；应用黑名单 | 按应用询问；提供“Always allow”选项 | 由你选择可以使用哪些应用 |
| 出处 | [Anthropic 帮助中心](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer) | [OpenAI 文档](https://learn.chatgpt.com/docs/computer-use) | [Gemini 版本说明](https://gemini.google/release-notes/) |

这些功能只能在各自的应用里使用。[内置 Computer Use 与 MCP 服务器对比](./built-in-computer-use.md)一页有详细比较。

## 其他方案更强的地方

- **Windows-MCP** 是成熟且用户众多的 Windows 服务器：用户群大得多，已列入 Claude 的连接器目录，在 PyPI 和 MCP Registry 上都有包，README 有 10 种语言，有同意对话框，支持 SSE 传输，还处理并记录了大量边界情况。
- **clawdcursor、Desktop Commander、agent-desktop 和 Cua Driver** 也能在 macOS 和 Linux 上运行。DeskUse 只支持 Windows。
- **Desktop Commander** 能编辑已有的 Excel 和 Word 文件、修改 PDF，提供托管的远程方案和 Docker 容器，从 2024 年起就有人在用。DeskUse 只能新建简单的文档。
- **clawdcursor** 会在你使用电脑时等待，之后自行继续；有可选开启的确认模式；还坦率说明了它为什么去掉策略关卡：“a click by coordinates went around it.”（按坐标点击绕过了它。）DeskUse 的拒绝规则是文本模式匹配，同样存在这类限制。
- **agent-desktop** 默认通过无障碍树操作，不移动指针；它出自 Vercel Labs，版本发布一直很稳定。
- **内置的 Computer Use**（Claude Desktop 和 ChatGPT 桌面应用）是厂商自家的功能，无需配置，会按应用逐个询问，并有厂商支持。
- **分发渠道。** 表中每个项目都能通过包管理器、注册表或目录安装。DeskUse 需要手动下载一个未签名的程序。

## 按需求选工具

- **你想要成熟、用户众多的 Windows MCP 服务器**：[Windows-MCP](./windows-mcp.md)。
- **你需要 macOS 或 Linux**：[agent-desktop、Cua Driver 或 clawdcursor](./cross-platform-tools.md)。
- **你只需要终端、文件和 Office 文档**：[Desktop Commander](./desktop-commander.md)。
- **你只用 Claude Desktop 或 ChatGPT 桌面应用**：先试试它的[内置 Computer Use](./built-in-computer-use.md)。
- **你只想让 Gemini 应用访问电脑上的文件、运行命令**：参见 [Gemini 应用桥接项目](./gemini-app-bridges.md)。
- **你想用一个原生 Windows 程序服务多个 AI 客户端，并且需要编号标记、OCR、文档工具，以及给云端应用用的 HTTPS 端点**：DeskUse。请先阅读[安全模型](../concepts/security-model.md)：审批提示默认关闭，程序没有签名；虽然完整的本机 OAuth 2.1 + `/mcp` + 桌面操作与审批链路已于 2026-12-07 在 Windows 11 上端到端实测通过，但各第三方云端托管客户端尚未做过端到端测试。

## 详细对比

- [DeskUse 与 Windows-MCP 对比](./windows-mcp.md)
- [内置 Computer Use（Claude、Codex、Gemini）与 MCP 服务器对比](./built-in-computer-use.md)
- [DeskUse 与 Desktop Commander 对比](./desktop-commander.md)
- [DeskUse 与 agent-desktop、cua、clawdcursor 对比](./cross-platform-tools.md)
- [让 Gemini 应用连接本地电脑：桥接项目对比](./gemini-app-bridges.md)
- [Windows 上的 Computer Use 是什么？](../concepts/computer-use.md)
