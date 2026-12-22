---
title: "内置 Computer Use（Claude、Codex、Gemini）与 MCP 服务器对比"
description: "Claude Desktop 和 ChatGPT 桌面应用在 Windows 上自带 Computer Use，Gemini 的仅限 Mac。何时该改用 DeskUse 这类不绑定客户端的 MCP 服务器。"
sidebar:
  label: "对比内置 Computer Use"
  order: 20
---

Claude Desktop 和 OpenAI 的 ChatGPT 桌面应用（配合 Codex）在 Windows 上自带 Computer Use（让 AI 操作电脑），Gemini 应用则只在 Mac 上提供；像 DeskUse 这样的 MCP 服务器是一个独立程序，能为任何 MCP 客户端在 Windows 上提供 Computer Use，代价是你要自己配置它、自己做好安全防护。

:::note[关于这份对比]
**最后核对：2026-12-03。** 厂商信息来自各厂商自己的页面，链接见表格。套餐、地区和名称经常变化，一切以厂商页面为准。DeskUse 的信息来自它的源代码。
:::

## 各厂商目前提供什么

| | Claude Desktop | ChatGPT 桌面应用（Codex） | Gemini 应用 |
|---|---|---|---|
| 平台 | macOS 和 Windows | macOS 和 Windows | 仅限 Mac |
| 谁能用 | Pro、Max 和 Ultra 套餐，在 Cowork 和 Claude Code 中使用。Team 和 Enterprise：beta 阶段，默认关闭，需所有者开启 | “ChatGPT Work and Codex”，限支持的地区；工作区管理员可以限制使用 | 美国的 Google AI Plus、Pro 和 Ultra 订阅用户，年满 18 岁，个人 Google 账号，语言为英语 |
| 权限 | 访问每个应用前都会询问；有应用黑名单；浏览器以及许多投资、交易和加密货币应用只能查看；在终端和代码编辑器里可以点击和滚动，但不能输入 | 使用某个应用前会询问，可选“Always allow”；不能自动操作终端应用，也不能操作 ChatGPT 自身 | 由你选择它能使用哪些应用；遇到登录和付款会暂停，执行敏感操作前可能会询问 |
| 如何使用屏幕 | 直接在你的桌面上操作。页面写明：“Computer use has no sandbox between Claude and your applications.”（Claude 和你的应用之间没有沙箱。） | 在 Windows 上，它在当前活动桌面上运行，不能在后台工作；它会移动指针、占用前台 | 在单独的窗口里工作，你可以继续使用屏幕 |
| 提到的其他防护 | 扫描提示注入的迹象；你可以随时停止它 | 你可以随时停止任务或接管 | 一键停止 |
| 出处 | [Anthropic 帮助中心](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer) | [OpenAI 文档](https://learn.chatgpt.com/docs/computer-use) | [Gemini 版本说明，2026-11-19](https://gemini.google/release-notes/) |

OpenAI 的页面现在把这项功能描述为 ChatGPT 桌面应用中的 Computer Use，“with ChatGPT Work and Codex”（随 ChatGPT Work 和 Codex 提供）。该页面没有写明最低 Windows 版本。

### Windows 上的 Gemini Computer Use

截至 2026-12-03，Gemini 没有 Windows 版的 Computer Use。Google 在 2026-11-19 的版本说明中为 Mac 版 Gemini 应用推出了这项功能，版本说明里没有宣布 Windows 桌面应用的相关内容。2026-09-24 的一篇媒体报道（[Android Authority](https://www.androidauthority.com/gemini-tasks-mode-desktop-leak-3715259/)）称 Google 正在“the Gemini desktop app”（Gemini 桌面应用）中测试 Tasks 模式和 Computer Use 设置；报道没有说明是哪个平台，而且它并不是正式公告。

Windows 上目前有的是 Gemini 应用的**自定义应用**：你可以按 HTTPS 地址添加自己的 MCP 服务器，之后 Gemini 就会调用该服务器的工具。DeskUse 可以充当这样的服务器。Google 只对部分账号开放自定义应用；条件和设置方法见 [Gemini 应用页面](../clients/gemini-app.md)。

### 模型 API 中的 Computer Use

Anthropic 的 [Computer Use 工具](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool)和 Google 的 [Gemini API Computer Use](https://aistudio.google.com/docs/computer-use) 面向开发者。模型给出要执行的操作；截图、点击和整个循环都由你自己的应用来完成。这是内置功能和 MCP 服务器之外的第三种选择：“电脑上的工具”这一部分由你自己来写。

## 内置版本做得更好的地方

- **厂商自家出品并提供支持。** 开发、安全和支持都由厂商负责。你不用额外安装任何东西，也不用运行未签名的程序。
- **按应用询问权限。** Claude 和 ChatGPT 在使用每个应用前都会询问，Claude 还允许你屏蔽应用。DeskUse 没有按应用的询问：默认情况下，它可以在除敏感窗口（密码管理器、凭据提示）以外的任何窗口中操作；除非你用 `--strict-approvals` 启动，否则高风险操作会无需确认直接执行。
- **终端。** Claude 不能在终端里输入，ChatGPT 不能自动操作终端应用。而 DeskUse 在默认模式下，向终端窗口输入和运行 Shell 命令都无需确认直接执行，只有一份破坏性命令清单始终拒绝。
- **提示注入检查。** Anthropic 表示它会扫描提示注入的迹象。DeskUse 只是把屏幕文本标记为给模型的不可信内容；没有任何机制保证模型会把它当作数据对待。
- **和你同时工作。** Gemini 的 Mac 功能在单独的窗口里工作。macOS 15 或更高版本上的 Claude 可以在后台窗口中工作。在 Windows 上，OpenAI 的功能会占用前台。DeskUse 只要发送真实输入，就会和你共用鼠标和键盘。你提出要求后，它可以[在你窗口后面的窗口里工作](../guides/work-in-background.md)，不占用鼠标和键盘，但拖拽、右键点击和某些菜单需要窗口在前台。

## MCP 服务器多了什么

- **一个程序，多个客户端。** 同一份 DeskUse 安装可以用于 Claude Code、Cursor、Codex、VS Code、Gemini CLI、Antigravity、Cline 和其他 MCP 客户端。换 AI 客户端时，控制电脑的方式不用变。这些配置都还没有做过端到端测试，每一份都依据厂商文档整理。
- **远程端点。** 接受自定义 MCP 服务器的云端应用（Gemini 应用的自定义应用、claude.ai 的自定义连接器）可以通过 HTTPS 访问你的电脑。DeskUse 随包提供了通过 Tailscale Funnel 获取公网地址的途径（需要 Tailscale 账号），并用 OAuth 和配对码保护新客户端的接入。这两种云端流程都还没有做过端到端测试，而且 Gemini 应用对谁能添加自定义应用有限制。
- **一个工具里不只有 GUI。** Shell 会话、文件工具、Excel/Word/PDF/CSV 读取，以及新建 `.xlsx` 和 `.docx` 文件，都和鼠标键盘放在一起，模型不必每一步都在 GUI 里点来点去。
- **能读、能改的规则。** 策略是你电脑上的一个文件。你可以看到哪些操作被评为高风险，加入你自己的关键词和应用，也能看到哪些规则始终生效。这些规则是文本模式匹配，不是沙箱。
- **能读的源代码。** 整个服务器以 MIT 许可证开源。

代价也是实实在在的：你要自己安装、自己更新、自己决定设置。程序没有代码签名。审批提示默认关闭。在把它接到任何地方之前，请先阅读[安全模型](../concepts/security-model.md)。

## 该用哪个

以下情况，用你的 AI 应用内置的 Computer Use：

- 你只用这一个应用，而且它在你的平台和套餐上支持 Computer Use；
- 你想要厂商提供的按应用权限提示和技术支持；
- 你不想运行或维护一个单独的程序。

以下情况，用 DeskUse 这样的 MCP 服务器：

- 你用多个 AI 客户端，或者用的客户端在 Windows 上没有内置 Computer Use（Cursor、VS Code、Gemini CLI、Cline、Gemini 应用）；
- 你想让云端应用通过 HTTPS 访问你的 Windows 电脑；
- 你想把 Shell、文件和文档与屏幕操作放在同一个工具里；
- 你想查看并修改那些决定哪些操作无需确认直接执行的规则。

两者可以并存。如果在同一个桌面上同时运行，请一次只跑一个任务：它们移动的是同一个鼠标，输入的也是同一批窗口。

## 相关页面

- [全部对比](./index.md)
- [DeskUse 与 Windows-MCP 对比](./windows-mcp.md)
- [Windows 上的 Computer Use 是什么？](../concepts/computer-use.md)
- [连接你的 AI 客户端](../clients/index.md)
