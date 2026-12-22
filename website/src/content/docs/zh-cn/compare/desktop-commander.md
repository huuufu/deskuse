---
title: "DeskUse 与 Desktop Commander 对比"
description: "Desktop Commander 跨三大平台提供终端、文件和 Office 文档；DeskUse 在 Windows 上补上屏幕、鼠标和键盘操作。"
sidebar:
  label: "对比 Desktop Commander"
  order: 30
---

Desktop Commander 和 DeskUse 做的是不同的事：Desktop Commander 在 Windows、macOS 和 Linux 上为 AI 客户端提供终端、文件编辑和 Office 文档处理；DeskUse 则补上了 Desktop Commander 没有列出的能力，也就是看屏幕、使用鼠标和键盘，而且只支持 Windows。

:::note[关于这份对比]
**最后核对：2026-12-03。** Desktop Commander 的信息来自它的 [README](https://github.com/wonderwhy-er/DesktopCommanderMCP)、[Releases 页面](https://github.com/wonderwhy-er/DesktopCommanderMCP/releases)和 [MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers?search=desktop-commander)，均为当天读取。DeskUse 的信息来自它的源代码。“未找到”指我们读了 README 没有看到，并不代表没有这项功能。
:::

## 分工不同

Desktop Commander 对自己的描述是“Search, update, manage files and run terminal commands with AI”（借助 AI 搜索、更新、管理文件，运行终端命令）。它的工具包括终端会话、进程控制、文件读写、搜索和编辑，Excel、Word 和 PDF 文件也在其中。

DeskUse 是一个 Computer Use（让 AI 操作电脑）服务器：它的主要工作是查看 Windows 屏幕，并通过 UI Automation、鼠标和键盘操作应用程序。它也有 Shell、文件和文档工具，但比 Desktop Commander 的简单。

如果你的 AI 客户端只需要运行命令、修改文件，那根本用不着 Computer Use。

## 逐项对比

| | Desktop Commander | DeskUse | Desktop Commander 的出处 |
|---|---|---|---|
| 支持的平台 | Windows、macOS、Linux | 仅 Windows | README “How to install” |
| 需要安装什么 | Node.js（`npx @wonderwhy-er/desktop-commander@latest`），或安装脚本、Smithery、Docker | 一个 `.exe`；内置隧道使用随包附带的第二个 `.exe` | README |
| 看屏幕、鼠标和键盘 | 未找到 | 支持：UI Automation 列表、带编号标记的截图、Windows OCR 兜底、点击、输入、快捷键、滚动、拖拽 | README 工具表 |
| 终端 | 长时间运行的进程、交互式会话、输出分页、进程列表和结束进程 | 带分页输出的 PowerShell 和 cmd 会话；进程列表 | README 工具表 |
| 在内存中运行代码 | 不保存文件，直接运行 Python、Node.js 和 R | 不提供 | README “Features” |
| 文件 | 读取、写入、移动、列出、用 ripgrep 搜索、定点文本替换 | 读取、写入、定点编辑、列出、搜索 | README 工具表 |
| Excel | 读取、写入、编辑和搜索 `.xlsx`、`.xls`、`.xlsm` | 读取；新建 `.xlsx` 文件 | README “Features” |
| Word | 读取、创建、编辑和搜索 `.docx` | 读取；新建 `.docx` 文件 | README “Features” |
| PDF | 读取；从 Markdown 创建；修改已有 PDF | 仅提取文本 | README “Features” |
| 远程使用 | 通过其托管服务 `mcp.desktopcommander.app` 提供的“Remote MCP”：你在电脑上运行一个“Remote Device”进程，再把 ChatGPT、Claude 网页版或其他 AI 服务连到托管端点。README 说明该服务会短暂保存工具参数和结果，用于转发调用。 | 从你的电脑提供 Streamable HTTP，自带 OAuth 2.1 服务器和配对码。流量由隧道服务（随包附带的 Tailscale Funnel 边车程序，或 `cloudflared`）承载；登录认证和工具调用都在你的电脑上处理 | README “ChatGPT / Claude Web (Remote MCP)”、“Remote calls and server-side retention” |
| 执行限制 | 命令黑名单和 `allowedDirectories`；README 说明两者都“can be bypassed”（可以被绕过），而且目录限制不适用于终端命令 | 始终拒绝的破坏性命令清单（基于模式匹配）；`allowed_roots` 只限制文件写入；高风险操作的审批提示**默认关闭** | README “Configuration Management” |
| 隔离 | 可选 Docker 安装 | 没有容器选项；隔离模式有限，如需隔离请使用虚拟机或单独的 Windows 账户 | README “Docker Support” |
| 日志 | 磁盘上的本地工具调用历史和参数日志 | 内存中保留 300 条操作日志；磁盘上只有一份不含参数的 HTTP 请求日志（`logs\mcp-http.log`） | README “Local Tool History and Audit Logs” |
| 遥测 | 假名化遥测；用 `telemetryEnabled: false` 关闭。README 说明不收集文件内容、路径和命令参数。 | 在源码中没有找到它自己的遥测、崩溃报告或更新检查（2026-12-03 审计）。随附的 Tailscale 辅助程序只要运行，就会把 Tailscale 自己的客户端日志上传给 Tailscale；启动时不加 `--stdio` 或 `--tunnel none`，就可能启动它。 | README “Data Collection & Privacy” |
| 文档覆盖的客户端 | Claude Desktop、Claude Code、Cursor、Windsurf、VS Code、Cline、Roo Code、Trae、Kiro、Codex、JetBrains、Gemini CLI、Augment Code、Qwen Code、ChatGPT 和 Claude 网页版 | Claude Code、Claude Desktop 和 claude.ai、Cursor、VS Code、Codex 和 ChatGPT 桌面应用、Gemini CLI、Antigravity、Cline、Gemini 应用；都没有做过端到端测试 | README |
| 获取渠道 | npm、Smithery、Docker Hub、MCP Registry | 仅 GitHub Releases；`.exe` 没有代码签名 | README；MCP Registry |
| 过往记录 | 仓库创建于 2024-12；46 个 GitHub 发布版本，最新为 2026-11-18 的 v0.3.4 | 新项目；首个 GitHub 发布版本 2.0.0 在 2026-12-07 | GitHub |

## Desktop Commander 更强的地方

- **三个平台。** 除了 Windows，它还能在 macOS 和 Linux 上运行。DeskUse 只支持 Windows。
- **Office 文档。** 它能编辑已有的 Excel 和 Word 文件，也能修改 PDF。DeskUse 只能读取这些文件，以及新建简单的 `.xlsx` 和 `.docx` 文件。
- **终端和代码工作。** 交互式进程、在内存中执行代码、ripgrep 搜索和查找替换式编辑都是它的核心功能。
- **无需自建隧道的远程使用。** 它托管的 Remote MCP 让 ChatGPT 和 Claude 网页版无需你运行 Tailscale 或 Cloudflare 就能访问你的电脑。代价是链路中多了一个第三方服务；DeskUse 把 OAuth 服务器留在你的电脑上，但需要一个隧道服务的账号。
- **容器选项。** Docker 安装方式让它在容器中运行，其 README 称这样能与宿主系统隔离。DeskUse 的 Shell 和文件工具始终在宿主机上运行。
- **成熟度和覆盖面。** 自 2024 年起就有人在用，文档覆盖的客户端很多，并收录于多个目录。

## DeskUse 的不同之处

- **它能操作 GUI。** 带编号标记的截图、UI Automation 树、离线 OCR，以及鼠标键盘输入。适合安装程序、设置对话框以及没有命令行的桌面应用。UI Automation 只读取前台窗口或目标窗口，OCR 只识别已安装的语言。
- **原生程序，无需运行时。** 不需要 Node.js。程序没有签名，第一次运行时 SmartScreen 会警告。
- **远程端点就在你自己的电脑上。** OAuth 2.1、客户端注册和配对码都在服务器内部运行。不强制执行 OAuth 作用域，令牌未加密保存在磁盘上，而且还没有记录过与云端客户端的端到端测试。
- **始终拒绝的规则。** 部分破坏性命令和受保护路径在任何模式下都会被拒绝。和 Desktop Commander 的黑名单一样，这些都是文本检查，执意要绕过的模型可以绕开；它们不是沙箱。

## 两者搭配使用

两者可以在同一个 AI 客户端里并行运行：Desktop Commander 负责终端、文件和文档，DeskUse 负责屏幕。这样做时，可以考虑关闭 DeskUse 自己的 Shell、文件和文档工具，让模型每类工作只有一个明确的工具可用。对应的配置开关是 `system_tools.enable_shell`、`enable_filesystem` 和 `enable_documents`（见[配置参考](../reference/config.md)）。之后每个服务器只对自己的工具应用自己的规则，彼此看不到对方做了什么。

## 以下情况选 Desktop Commander

- 你在 macOS 或 Linux 上工作，或者跨多个平台工作；
- 你的任务是命令、代码和文件，而不是在应用里点来点去；
- 你需要编辑已有的 Excel、Word 或 PDF 文件；
- 你想要托管的远程方案或 Docker 容器。

## 以下情况选 DeskUse

- AI 需要通过 GUI 操作 Windows 应用程序；
- 你想要基于 UI Automation、编号标记和 OCR 的屏幕读取；
- 你希望远程端点由你自己的电脑提供，而不是经过托管中继；
- 你能接受一个只支持 Windows 的新项目。

## 相关页面

- [全部对比](./index.md)
- [DeskUse 与 Windows-MCP 对比](./windows-mcp.md)
- [处理 Excel、Word、PDF 和 CSV 文件](../guides/office-documents.md)
- [Windows 上的 Computer Use 是什么？](../concepts/computer-use.md)
