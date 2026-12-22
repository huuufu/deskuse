---
title: "连接 AI 客户端：各客户端的 MCP 配置方法"
description: "Windows MCP 配置：Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline 和 Gemini 应用的接入方法与测试状态。"
sidebar:
  label: 概览
  order: 0
---

要连接 AI 客户端，就把 DeskUse 加进客户端的 MCP 配置：同一台电脑上的客户端会通过 stdio 自己启动服务器，运行在厂商云端的客户端则通过 HTTPS 加 OAuth 访问它。

MCP（Model Context Protocol）是 AI 客户端调用工具所用的协议。两种连接方式提供的工具相同：默认只有一个工具 `deskuse`；加上 `--full-tools` 则有 41 个工具（`deskuse` 加上 40 个细分工具）。

## 本地还是远程？

| 你的 AI 客户端运行在哪里 | 用哪种方式 | 需要什么 |
| --- | --- | --- |
| 同一台 Windows 电脑上（Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline） | **本地（stdio）。** 客户端启动 `deskuse.exe serve --stdio` | `deskuse.exe` 的完整路径。不需要账号，不需要隧道，也不开放端口 |
| 厂商的云端（Gemini 应用、claude.ai） | **远程（Streamable HTTP + OAuth）。** 客户端调用你的 MCP 地址 | 以 HTTP 模式运行、带公网 HTTPS 地址的 DeskUse，以及显示在你电脑上的 6 位配对码。详见[远程访问](../guides/remote-access.md) |

如果客户端两种方式都支持，先用本地方式。它涉及的环节更少。

## 客户端

每一行都是 **据文档和代码推导，未测试**：配置格式来自厂商文档，服务器行为来自源代码，但还没有人让客户端和 DeskUse 实际跑通过一次端到端流程。见[“未测试”是什么意思](#what-untested-means)。

| 客户端 | 本地 | 远程 | 配置写在哪里 | 格式可信度 | 最后核对 |
| --- | --- | --- | --- | --- | --- |
| [Claude Code](./claude-code.md) | 支持 | 支持 | `claude mcp add`，或项目里的 `.mcp.json` | 高 | 2026-12-03 |
| [Claude Desktop 和 claude.ai](./claude-desktop.md) | 支持（Claude Desktop） | 支持（自定义连接器） | `%APPDATA%\Claude\claude_desktop_config.json`；连接器在 Claude 的设置里 | 高 | 2026-12-03 |
| [Gemini 应用](./gemini-app.md) | 不支持 | 支持（自定义应用） | Gemini 网页版的设置 | 见该页 | 见该页 |
| [Cursor（Grok Build）](./cursor.md) | 支持 | 支持 | `~/.cursor/mcp.json` 或 `.cursor/mcp.json` | 中 | 2026-12-03 |
| [VS Code（GitHub Copilot）](./vscode-copilot.md) | 支持 | 支持（登录方式未核实） | `~/.copilot/mcp-config.json`；旧版 `.vscode/mcp.json` | 高 | 2026-12-03 |
| [Codex CLI 和 ChatGPT 桌面应用](./codex.md) | 支持 | 支持 | `~/.codex/config.toml` 或 `codex mcp add` | 高（Codex CLI），中（ChatGPT 桌面应用） | 2026-12-03 |
| [Gemini CLI](./gemini-cli.md) | 支持 | 支持 | `~/.gemini/settings.json` | 高 | 2026-12-03 |
| [Antigravity](./antigravity.md) | 支持 | 支持 | `~/.gemini/config/mcp_config.json` | 中高 | 2026-12-03 |
| [Cline](./cline.md) | 支持 | 支持（登录方式未核实） | `cline_mcp_settings.json` | 中高 | 2026-12-03 |
| [Devin Desktop（原 Windsurf）](./devin-desktop.md) | 厂商文档有说明，暂无配置片段 | 厂商文档有说明，暂无配置片段 | 厂商给出的是 `~/.config/devin/mcp_config.json`；Windows 上的路径未核实 | 低 | 2026-12-03 |
| [其他任意 MCP 客户端](./other-clients.md) | 通用命令 | 通用端点 | 你所用客户端的 MCP 设置 | 不适用 | 不适用 |

`~` 表示你的用户目录，通常是 `C:\Users\<you>`。

## 到处通用的同一段配置

大多数本地客户端都接受下面这段配置，放在各客户端页面指明的键下（多数客户端是 `mcpServers`）：

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

Windows 上要注意的几条：

1. **使用 `deskuse.exe` 的绝对路径。** 只写 `deskuse.exe`，只有在它所在的文件夹已加入 `PATH` 时才能用。
2. **在 JSON 里转义反斜杠。** 要写成 `C:\\Tools\\deskuse\\deskuse.exe`，不能写 `C:\Tools\...`。单个反斜杠会让文件无效，或者改变路径。
3. **不要用 `cmd /c` 包一层。** 只有 `.cmd` 和 `.bat` 启动器（例如 `npx`）才需要这样做。`deskuse.exe` 是原生程序。
4. **合并，不要覆盖。** 如果配置文件已经存在，就把 `deskuse` 条目加进现有的 `mcpServers` 对象里。
5. **参数里保留 `serve --stdio`。** 少了它们，程序不会和你的客户端通信，而是启动 HTTP 服务器和托盘；它默认的隧道模式 `auto` 还可能把服务器公开到互联网上。

可选参数，放在 `"--stdio"` 之后：

| 参数 | 作用 |
| --- | --- |
| `--full-tools` | 列出 41 个工具（`deskuse` 加上 40 个细分工具），而不是只有 `deskuse` |
| `--strict-approvals` | 高风险操作前先询问。stdio 模式下没有任何界面能显示询问，所以请先读 [stdio 模式的限制](#limits-of-stdio-mode) |

如果要使用单独的配置文件，把 `"--config", "C:\\path\\to\\config.json"` 放在 `"serve"` 之前。见[命令行参考](../reference/cli.md)。

## stdio 模式的限制

在 stdio 模式下，客户端启动 `deskuse.exe serve --stdio`，通过标准输入和标准输出与它交换消息。这时服务器没有自己的窗口，只有 AI 操作时显示的[实时浮层](../concepts/human-control.md#the-live-overlay)。由此带来以下后果：

- **没有控制台，没有托盘图标。** 也没有配对码、隧道和 OAuth；stdio 用不到这些。
- **只有一个地方可以恢复。** 控制权在你手里时，屏幕顶部的状态条上有**恢复**和**停止**两个按钮。如果是你在操作进行中用了鼠标或键盘，等你空闲满 10 秒，控制权也会自动交还给 AI；紧急停止或人工接管之后，则必须按**恢复**。状态条过一段时间会消失，AI 再次尝试操作时又会出现。如果你关闭了它（`control_guard.overlay.status: false`），或者用 `--no-guards` 启动了服务器，就只能在客户端里重启 MCP 服务器。见[保持掌控](../concepts/human-control.md)。
- **没有审批提示。** 审批默认关闭，所以高风险操作会无需确认直接执行。如果加上 `--strict-approvals`，状态条会提示有审批在等待，但没有地方可以答复：每个高风险操作都会在 60 秒后以 `APPROVAL_TIMEOUT` 失败。
- **一次只执行一个工具调用。** 工具调用按到达的顺序逐个执行。只要有一个在等待，比如一个最多等待 `timeout_ms`（默认 30 秒）的 `shell_start`，或者一个高风险操作在等一个不可能到来的审批、要等 60 秒，后面的工具调用就都得等，包括状态查询。`ping` 之类的其他请求在此期间照常应答，客户端也可以[撤回调用](../concepts/human-control.md#taking-a-call-back)。在 HTTP 模式下，调用是并行执行的，只有桌面操作之间会互相等待。
- **服务器随客户端一起结束。** 如果在操作进行中关闭了启动服务器的应用，这个操作也会结束。
- **快捷键归第一个实例。** 紧急停止快捷键属于最先注册它们的那个 DeskUse 进程。如果 HTTP 服务器或另一个 stdio 实例已在运行，新进程就注册不了，按下快捷键停下的会是另一个实例。注册失败只会在服务器日志里留下一行记录。
- **共用设置。** 不加 `--config` 时，stdio 进程读取的 `config.json` 和 `policy.yaml` 与 HTTP 服务器相同（在 `%LOCALAPPDATA%\DeskUse` 里），首次运行时会创建它们。
- **日志输出到标准错误。** 在哪里能看到取决于客户端；各客户端页面都有说明。

两种模式下的默认行为见[安全模型](../concepts/security-model.md)。停止和恢复的详细说明见[保持掌控](../concepts/human-control.md)。

## “未测试”是什么意思

每个客户端页面都带有以下两个标签之一：

| 标签 | 含义 |
| --- | --- |
| **已测试** | 有人用指定版本的 DeskUse 实际运行过这个客户端，并在页面的“测试环境”框里记录了客户端版本、Windows 内部版本号和日期 |
| **据文档和代码推导，未测试** | 配置格式来自厂商文档，可信度分为高、中、低；服务器行为来自源代码。没有做过端到端运行 |

目前所有客户端页面都是 **据文档和代码推导，未测试**。示例中的 `.exe` 路径是按各厂商文档里的格式写出来的；没有哪个厂商页面给出过原生 Windows `.exe` 的示例。客户端产品和它们的配置文件经常变化，所以每个页面还会注明最后核对的日期，并附上厂商自己页面的链接。

## 报告你的结果

如果你配置了某个客户端，请告诉我们结果，成功了也请说一声。提交一份[客户端兼容性报告](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml)，写明客户端名称和版本、DeskUse 版本（`deskuse.exe --version`）、用的是 stdio 还是远程方式，以及发生了什么。发帖前请删掉配对码、令牌和你的公网地址。一个页面要从“未测试”变成“已测试”，靠的就是这样一份信息完整的报告。

下一步：[快速开始](../start/quickstart.md) · [安全模型](../concepts/security-model.md) · [Gemini 应用](./gemini-app.md)
