---
title: "DeskUse 与 agent-desktop、cua、clawdcursor 对比"
description: "跨平台 Computer Use 工具与只支持 Windows 的 MCP 服务器对比：实现方式、平台、传输方式和安全设计。"
sidebar:
  label: "对比跨平台工具"
  order: 40
---

agent-desktop、Cua Driver 和 clawdcursor 为 AI 智能体提供 Windows、macOS 和 Linux 上的 Computer Use（让 AI 操作电脑），而 DeskUse 只支持 Windows；如果你需要不止一个操作系统，请从这三个里选一个。

:::note[关于这份对比]
**最后核对：2026-12-03。** 每个项目的信息都来自它自己的 README（链接见下文）和 GitHub Releases 页面，均为当天读取。DeskUse 的信息来自它的源代码。“未找到”指我们读了 README 没有看到，并不代表没有这项功能。“未核实”指我们无法判断。
:::

## 各项目的自我介绍

**[agent-desktop](https://github.com/vercel-labs/agent-desktop)**（Vercel Labs，Apache-2.0）。“Computer use for AI agents: see and operate desktop apps on macOS, Windows, and Linux through the OS accessibility tree.”（面向 AI 智能体的 Computer Use：通过操作系统的无障碍树，在 macOS、Windows 和 Linux 上查看并操作桌面应用。）它以 JSON 形式返回无障碍树，每个元素带一个引用，智能体针对这些引用执行操作。它以 CLI 和 C 库的形式发布，`agent-desktop mcp` 通过 stdio 把它的命令作为 MCP 工具提供。在 Windows 上它使用 UI Automation，需要 Windows 10 1809 或更高版本。

**[Cua Driver](https://github.com/trycua/cua)**（Cua AI, Inc.，MIT）。它是 cua 仓库的一部分；该仓库的 README 现在首先介绍的是 Cua Spaces，一个采用源码可用（source-available）许可证的独立桌面应用。Cua Driver 的描述是“Background computer-use driver for any agents. Speaks MCP over stdio”（适用于任何智能体的后台 Computer Use 驱动，通过 stdio 使用 MCP）。它提供 CLI、MCP 和 SDK，在 Windows 上用 PowerShell 脚本安装，并称“when the app and platform support it”（在应用和平台支持时）可以不移动你的指针、不抢占焦点。本页只比较 Cua Driver。

**[clawdcursor](https://github.com/AmrDab/clawdcursor)**（MIT）。一个“free, open-source (MIT) MCP server”（免费、开源（MIT）的 MCP 服务器），为任何 MCP 客户端提供六个工具，用来操作一台真实的 Windows、macOS 或 Linux 电脑。它先读无障碍树，其次用 OCR，最后才用截图；每次操作后，它都会报告变化是否得到确认。

## 逐项对比

| | agent-desktop | Cua Driver | clawdcursor | DeskUse |
|---|---|---|---|---|
| 支持的平台 | macOS 13+、Windows 10 1809+、Ubuntu 24.04+ | macOS、Windows、Linux | Windows 10/11、macOS 12+、Linux（X11 和 Wayland） | 仅 Windows |
| 安装 | `npm install -g agent-desktop`（包含原生二进制文件），或 Releases 页面里的原生压缩包；macOS 和 Linux 上可用 Homebrew | Windows 上用 `irm https://cua.ai/driver/install.ps1 \| iex` | Claude Code 插件、用于 Claude Desktop 的 `.mcpb`，或 `npm i -g clawdcursor`（Node.js 20+） | GitHub Release 中的一个 `.exe`；隧道使用随包附带的第二个 `.exe` |
| MCP 传输方式 | stdio | stdio | stdio；`127.0.0.1` 上的 HTTP，使用 Bearer 令牌 | stdio；面向远程客户端的 Streamable HTTP，带 OAuth |
| 如何读取屏幕 | 带元素引用的无障碍树；“without screenshots or pixel matching”（不用截图或像素匹配）；也有 `screenshot` 命令 | 包含树和截图的窗口状态；为拒绝处理图片的模型提供 `--text-only` 模式 | 先无障碍树，再 OCR，最后截图；浏览器页面通过它自己用 Playwright 控制的浏览器读取 | 前台窗口或目标窗口的 UI Automation 列表，带编号标记的截图 |
| OCR | 未找到 | 可选的感知扩展（采用单独的许可证，含一个 AGPL-3.0 组件） | Windows 上用 `Windows.Media.Ocr`，另有 Apple Vision、Tesseract | `Windows.Media.Ocr`，仅限已安装的语言 |
| 不移动指针的操作 | 默认支持（“headless”）；`--headed` 允许物理输入 | 在应用和平台支持时 | 通过无障碍树按名称操作；在 Windows 上通过窗口消息 | 点击元素和输入时优先使用 UI Automation 的控件模式；否则使用真实输入，[在后台](../guides/work-in-background.md)工作时除外 |
| Shell 和文件 | 在其命令列表中未找到 | Cua Driver 未核实 | 不在其工具列表中 | Shell 会话、文件工具、Excel / Word / PDF / CSV 读取 |
| 你已登录的浏览器 | 未核实 | 要附加到已登录的现有 Chromium 配置文件，需要显式指定 `--grant existing-profile` | 通过 Playwright 使用它自己的浏览器配置文件；你自己的浏览器通过无障碍树读取 | 通过 CDP 操作标签页、导航、读取页面文本，仅限你自己用调试端口启动的 Chrome |
| 执行前询问 | 未找到 | 权限模式：`standard`（不提示，默认）、`bounded`（只允许经过审核的清单中的工具）、`unrestricted` | 没有策略引擎；一次性同意；可选的确认模式（`CLAWD_CONFIRM=1`），在发送、删除、付款或关闭前等待确认 | 审批提示**默认关闭**；`--strict-approvals` 为一份高风险操作清单开启提示 |
| 始终拒绝的规则 | 未找到 | 未核实 | 一小份会锁定电脑或结束会话的按键清单；从不向 AI 助手窗口输入；从不读取密码值 | 基于模式匹配的破坏性命令和受保护路径清单；遮蔽敏感窗口；在观测中遮蔽密码框，UI Automation 及时响应时，操作后也会遮蔽；不是沙箱 |
| 停止与让位 | 未找到 | 未核实 | 屏幕上浮动小条里的停止按钮和暂停；等你空闲 1 秒后自行继续 | 紧急停止快捷键；控制权在你手里时，屏幕上的状态条有“恢复”和“停止”按钮；控制台和托盘（HTTP 模式）；检测到你的输入就让出控制权，等你空闲 10 秒后自行继续 |
| 云端 AI 应用的远程访问 | 未找到 | Cua Driver 未找到（cua SDK 的 `cua host setup` 可以让你自己的计算机通过 cua.ai 中继被访问；README 没有说明可以把它用于云端 AI 应用） | 没有面向云端应用的文档；它的 HTTP 服务器绑定在 `127.0.0.1`，README 建议用 SSH 隧道从其他机器访问 | 支持，通过随包附带的 Tailscale Funnel 边车程序或 `cloudflared`；目前尚未用云端客户端测试过 |
| GitHub 发布版本 | 52 个，最新为 2026-12-01 的 v1.4.0 | 随 cua 仓库的其他包一起发布 | 57 个，最新为 2026-11-20 的 v2.3.0 | 新项目，2026-12-07 首次发布 |

出处：[agent-desktop README](https://github.com/vercel-labs/agent-desktop)、[cua README](https://github.com/trycua/cua) 和 [Cua Driver README](https://github.com/trycua/cua/tree/main/libs/cua-driver)、[clawdcursor README](https://github.com/AmrDab/clawdcursor)，以及各项目的 Releases 页面；均于 2026-12-03 读取。

## 它们更强的地方

- **平台。** 三者除了 Windows，都还能在 macOS 和 Linux 上运行。DeskUse 只支持 Windows；它的屏幕读取、输入和策略都建立在 Windows API 之上。
- **背后的支持和发布节奏。** agent-desktop 是 Vercel Labs 的产品，cua 背后是一家有文档网站和基准测试的公司。agent-desktop 和 clawdcursor 各有 50 多个 GitHub 发布版本。DeskUse 是新项目，2026-12-07 首次发布。
- **和你同时工作。** agent-desktop 默认通过无障碍树操作，不移动指针。clawdcursor 会在你使用电脑时等待，之后自行恢复。DeskUse 默认会把要操作的窗口切到最前面，回退到真实输入时会和你共用鼠标键盘；被你打断后，它会等待 10 秒。如果调用或设置要求，它可以[在后台工作](../guides/work-in-background.md)。
- **把安全上的限制写清楚。** clawdcursor 的 README 把它强制执行的和不强制执行的分开说明，并解释了它为什么在 2.0 中去掉策略关卡：“a click by coordinates went around it.”（按坐标点击绕过了它。）DeskUse 的拒绝规则也有同类限制：它们匹配的是文本模式，不是沙箱。
- **分发渠道。** npm、Homebrew、Claude Code 插件和 `.mcpb` 扩展让这些工具更容易安装和更新。clawdcursor 还收录于 MCP Registry。

## DeskUse 的不同之处

- **带 OAuth 的远程端点。** 这三个项目的 README 都没有说明云端 AI 应用（例如 Gemini 应用）如何通过 HTTPS 连接它们。DeskUse 有一个带配对码的 OAuth 2.1 服务器，还随包附带隧道。它不强制执行 OAuth 作用域，令牌未加密存储，隧道需要 Tailscale 账号，而且还没有任何云端客户端做过端到端测试。
- **策略文件。** 哪些操作算高风险、哪些应用可以启动、哪些路径受保护，都写在一个你可以编辑的 YAML 文件里。审批提示默认关闭，所以这个文件主要决定的是哪些操作始终拒绝。
- **截图上的编号标记。** 模型可以按编号指向元素，服务器在执行前会确认它仍是同一个元素。
- **Shell、文件和文档在同一个服务器里。** 读取 Excel、Word、PDF 和 CSV，新建 `.xlsx` 和 `.docx` 文件。不编辑已有文档。
- **无需安装运行时。** 原生 Windows 程序，但没有代码签名。

## 仍有人搜索的已归档项目

截至 2026-12-03，这些项目已在 GitHub 上归档（只读，不再更新）。列出它们是为了让你了解其状态，而不是作为替代方案。

| 项目 | 简介 | 状态 |
|---|---|---|
| [UI-TARS-desktop](https://github.com/bytedance/UI-TARS-desktop) | ByteDance（字节跳动）的多模态智能体套件（Agent TARS 和 UI-TARS-desktop） | 已在 GitHub 上归档 |
| [bytebot](https://github.com/bytebot-ai/bytebot) | 在容器化 Linux 桌面中工作的自托管桌面智能体 | 已在 GitHub 上归档 |
| [MCPControl](https://github.com/claude-did-this/MCPControl) | 一个用于 Windows 自动化的 MCP 服务器 | 已归档；其 README 说明它于 2026 年 11 月归档，不再维护 |

## 以下情况选跨平台工具

- 你现在或将来需要 macOS 或 Linux；
- 你想按无障碍名称操作，尽量少用或不用真实指针（agent-desktop、clawdcursor）；
- 你想要一个已有长期发布记录、背后有团队或公司的工具；
- 你的 AI 客户端运行在同一台电脑上，所以只需要 stdio。

## 以下情况选 DeskUse

- 你只需要 Windows；
- 云端 AI 应用需要通过 HTTPS 和 OAuth 访问你的电脑；
- 你想在一个 Windows 程序里同时获得编号标记、可编辑的策略文件和文档工具；
- 你能接受一个客户端配置尚未做过端到端测试的新项目。

## 相关页面

- [全部对比](./index.md)
- [DeskUse 与 Windows-MCP 对比](./windows-mcp.md)
- [DeskUse 与 Desktop Commander 对比](./desktop-commander.md)
- [Windows 上的 Computer Use 是什么？](../concepts/computer-use.md)
