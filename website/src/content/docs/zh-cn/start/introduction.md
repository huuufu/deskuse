---
title: "DeskUse 是什么：让 AI 操作 Windows 电脑的 MCP 服务器"
description: "DeskUse 是开源 MCP 服务器：让 Claude Code、Cursor、Gemini 应用等 AI 客户端看见并操作 Windows 电脑。"
sidebar:
  label: "DeskUse 是什么？"
  order: 10
---

DeskUse 是一款开源 MCP 服务器，让 Claude Code、Cursor、Codex、Gemini 应用等 AI 客户端看见并操作 Windows 电脑：屏幕、鼠标键盘、Shell、文件、Office 文档和 Chrome。

## 它是什么

DeskUse 是一个原生 Windows 程序 `deskuse.exe`，使用 MCP（AI 客户端调用工具所用的协议）通信。AI 客户端向它发出工具调用，服务器就在它所在的电脑上截图、点击、输入或运行命令，再把结果发回去。

这就是人们说的 Windows 上的 Computer Use（让 AI 操作电脑）：模型通过屏幕上看到的内容来使用真实的应用，而不是调用应用的 API。[Computer Use 是什么？](../concepts/computer-use.md)一文介绍了这个概念本身。

- 不需要安装 Python、Node.js 或 .NET 运行时。内置的公网 HTTPS 地址要用到随包附带的第二个程序 `deskuse-tsfunnel.exe`。
- 只能在 Windows 上运行。开发环境是 Windows 11；Windows 10 未测试，程序也不检查 Windows 版本。
- 以 MIT 许可证发布。

## AI 客户端能用它做什么

| 能力 | 做什么 | 限制 |
|---|---|---|
| 看屏幕 | 截图上的每个按钮和输入框都有编号，信息读取自 Windows UI Automation（UI 自动化）。模型可以说“点击 7”，服务器会先确认 7 号元素还在，再执行。 | 一次观测只列出前台窗口或目标窗口，最多 120 个元素。编号在 60 秒内有效。 |
| 按名称找东西 | 模型说出控件的名称（“点击保存”“在‘姓名’里输入”）或菜单项的路径（“文件 > 导出为 PDF”），不必先截图。它可以等到某样东西出现，读取窗口中的文字，还能放大屏幕的一小部分。 | 没有名称的控件需要用编号或位置。有几个同样匹配时，模型必须说明是哪一个。 |
| 读出别的工具读不到的文字 | 应用暴露的界面元素很少时，由 Windows 自带的 OCR 离线识别屏幕上的文字。 | 只能识别你的 Windows 用户已安装的语言。OCR 给出的是文本行，不是控件。 |
| 使用鼠标和键盘 | 点击、输入、按快捷键、滚动、拖拽和排列窗口，可以一步一步来，也可以在一次调用中最多执行 50 步。点击时它会优先走 UI Automation，所以很多点击不会移动你的光标。 | 输入文字、坐标点击、右键和双击、快捷键以及拖拽使用真实输入，这时鼠标和键盘由你和 AI 共用。[在后台](../guides/work-in-background.md)工作时两者都用不到，但有些事做不到。 |
| 运行命令、处理文件 | PowerShell 和 cmd 会话；文件的读取、写入、编辑、列出和搜索。 | 命令和文件改动以你的 Windows 账户权限执行。没有沙箱。 |
| 在你的窗口后面工作 | 你提出要求后，AI 会操作位于你窗口后面的窗口，鼠标、键盘和焦点都留给你。见[在后台工作](../guides/work-in-background.md)。 | 拖拽和右键点击需要窗口在最前面。被完全遮住的浏览器不会绘制画面。 |
| 处理文档 | 不装 Office 也能读取 Excel、Word、PDF 和 CSV 文件，并能新建 `.xlsx` 和 `.docx` 文件。 | 不能编辑已有文档。PDF 只做文本提取。 |
| 读取 Chrome 标签页、打开网址 | 在你自己带远程调试端口启动的 Chrome 中列出标签页、打开网址、读取页面文字。 | 服务器从不替你用这个端口启动 Chrome。也不能通过 Chrome 的调试端口点击或填写表单。 |

默认情况下，以上能力在客户端看来只是一个工具 `deskuse`。启动服务器时加上 `--full-tools`，则会列出 41 个工具：`deskuse` 加上 40 个细分工具。[工具参考](../reference/tools.md)列出了全部操作。

屏幕必须处于解锁状态：桌面锁定或不是交互式会话时，截屏会失败。

## 两种连接方式

| | 本机（stdio） | 远程（HTTPS + OAuth） |
|---|---|---|
| 适用于 | 在同一台电脑上运行的 AI 客户端：Claude Code、Cursor、Codex、VS Code（GitHub Copilot）、Gemini CLI、Antigravity、Cline | 运行在厂商云端的 AI 应用，例如 Gemini 应用或 claude.ai |
| 工作方式 | 客户端自己启动 `deskuse.exe serve --stdio`，通过标准输入和标准输出与它通信。 | 服务器在你的电脑上运行，通过 Streamable HTTP 访问。新客户端要用 OAuth 2.1 和只显示在你电脑上的 6 位配对码登录。 |
| 需要什么 | 程序本身。`deskuse.exe connect` 会把它加进自己支持的客户端；其他客户端需要在 MCP 配置里加一段配置 | 一个公网 HTTPS 地址。随包附带的 Tailscale Funnel 边车程序可以提供，但需要 Tailscale 账号。 |
| 从这里开始 | [快速开始](./quickstart.md) | 先看[远程访问](../guides/remote-access.md)，再看 [Gemini 应用](../clients/gemini-app.md) |

Gemini 应用只向部分账号开放自定义 MCP 服务器（例如身在美国、年满 18 岁、使用个人 Google 账号的用户）。当前条件见 [Gemini 应用页面](../clients/gemini-app.md)。

目前还没有任何一个客户端的配置做过端到端测试，每一种都是依据客户端厂商的文档推导出来的。[连接 AI 客户端](../clients/index.md)列出了每个客户端的状态。

## 哪些事它不会先问你

默认情况下审批提示是关闭的：策略判定为高风险的操作，例如点击“删除”按钮、向终端输入、运行 `Remove-Item`，都会无需确认直接执行。启动服务器时加上 `--strict-approvals`，每一项都会先等你确认。询问会显示在 Windows 对话框中；你自己启动的服务器还会在它的本地控制台中询问。

有些操作始终拒绝，例如格式化磁盘、用文件工具向 `C:\Windows` 下写入。这些规则匹配的是文本模式，不是沙箱。完整的默认行为见[安全模型](../concepts/security-model.md)。

你看得见它在做什么，也可以让它停下。AI 操作时，第二个指针、发光的屏幕边缘和屏幕顶部的状态条会显示正在发生什么。<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 是紧急停止快捷键；AI 正在操作时你动一下鼠标或键盘，它就会让出控制权。这些都有限制，见[保持掌控](../concepts/human-control.md)。

## 它不是什么

- **不是沙箱。** 命令和文件改动都发生在你真实的电脑上，用的是你账户的权限。内置的隔离模式能力有限，见[隔离模式](../concepts/isolation-modes.md)。
- **不是截图的隐私过滤器。** 密码管理器窗口在每张截图中都会被涂黑，密码框在观测截图中、以及多数情况下在操作后返回的截图中也会被涂黑（见[已知限制](../help/known-limitations.md#security-limits)），但屏幕上能看到的其他内容都会以图片形式发给你的 AI 客户端及其模型提供商。见[哪些数据会离开你的电脑](../concepts/privacy.md)。
- **不跨平台。** 只支持 Windows。
- **没有代码签名。** 第一次运行时 Windows SmartScreen 会弹出警告。见[“Windows 已保护你的电脑”](../help/smartscreen.md)。
- **不是 Google 的产品。** DeskUse 是独立的开源项目，与 Google 无关联，非官方项目，也没有得到 Google 的认可或赞助。

## 下一步

- [快速开始](./quickstart.md)：在这台电脑上连接 Claude Code、Cursor 或 Codex。
- [安装](./install.md)：下载、校验哈希值、选择存放目录。
- [安全模型](../concepts/security-model.md)：默认情况下 AI 能做什么。
- [已知限制](../help/known-limitations.md)：它目前还做不到的事。
