---
title: "连接 AI 客户端：各客户端的 MCP 配置方法"
description: "Windows MCP 配置：Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline 和 Gemini 应用的接入方法与测试状态。"
sidebar:
  label: 概览
  order: 0
---

要连接这台电脑上的 AI 客户端，运行 `deskuse.exe connect`，它会把 DeskUse 加进客户端的 MCP 配置；也可以手动添加。运行在厂商云端的客户端则通过 HTTPS 加 OAuth 访问你的电脑。

MCP（Model Context Protocol）是 AI 客户端调用工具所用的协议。两种连接方式提供的工具相同：默认只有一个工具 `deskuse`；加上 `--full-tools` 则有 41 个工具（`deskuse` 加上 40 个细分工具）。

## 本地还是远程？

| 你的 AI 客户端运行在哪里 | 用哪种方式 | 需要什么 |
| --- | --- | --- |
| 同一台 Windows 电脑上（Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline） | **本地（stdio）。** 客户端启动 `deskuse.exe serve --stdio` | `deskuse.exe` 的完整路径。不需要账号，不需要隧道，也不开放端口 |
| 厂商的云端（Gemini 应用、claude.ai） | **远程（Streamable HTTP + OAuth）。** 客户端调用你的 MCP 地址 | 以 HTTP 模式运行、带公网 HTTPS 地址的 DeskUse，以及显示在你电脑上的 6 位配对码。详见[远程访问](../guides/remote-access.md) |

如果客户端两种方式都支持，先用本地方式。它涉及的环节更少。

## 用一条命令完成

```powershell
C:\Tools\deskuse\deskuse.exe connect
C:\Tools\deskuse\deskuse.exe connect cursor
```

第一行列出在这台电脑上找到的 AI 客户端。第二行把 DeskUse 加进其中一个，之后请重新启动这个客户端。它支持 Claude Code、Claude Desktop、Codex、Cursor、VS Code（GitHub Copilot）、Gemini CLI、Antigravity 和 Cline。各客户端在命令中的名称、具体写入什么内容，以及怎样移除，见 [`connect`](../reference/cli.md#connect)。

如果 DeskUse 是独立运行的，在它的[控制台](../guides/autostart-and-tray.md#the-local-console)里点按钮也能完成：打开**连接**，再选**本机上的智能体**。

如果想手动配置，或者 `connect` 不支持你的客户端，请看该客户端的页面。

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

手动配置客户端时，要添加的就是下面这段配置。大多数本地客户端都接受它，放在各客户端页面指明的键下（多数客户端是 `mcpServers`）：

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
| `--strict-approvals` | 高风险操作前先在电脑上的 Windows 对话框中询问你。见[严格审批模式](../guides/strict-approvals.md) |

`deskuse connect` 不会写入这两个参数。如果你手动把其中一个加进条目，以后再对这个客户端运行 `connect` 时，它会被去掉。在 [`config.json`](../reference/config.md) 中设置 `"compact_tool_mode": false` 和 `"autonomous_mode": false`，效果分别与它们相同，而且对所有客户端都有效。

如果要使用单独的配置文件，把 `"--config", "C:\\path\\to\\config.json"` 放在 `"serve"` 之前。见[命令行参考](../reference/cli.md)。

## stdio 模式的限制

在 stdio 模式下，客户端启动 `deskuse.exe serve --stdio`，通过标准输入和标准输出与它交换消息。这时服务器没有自己的窗口，只有 AI 操作时显示的[实时浮层](../concepts/human-control.md#the-live-overlay)。由此带来以下后果：

- **没有控制台，没有托盘图标。** 也没有配对码、隧道和 OAuth；stdio 用不到这些。
- **在状态条里恢复。** 控制权在你手里时，屏幕顶部的状态条上有**恢复**和**停止**两个按钮。如果是你在操作进行中用了鼠标或键盘，等你空闲满 10 秒，控制权也会自动交还给 AI；紧急停止或人工接管之后，则必须按**恢复**。状态条过一段时间会消失，AI 再次尝试操作时又会出现。如果你关闭了它（`control_guard.overlay.status: false`），或者用 `--no-guards` 启动了服务器，请在客户端里重启 MCP 服务器来结束暂停或接管。对于紧急停止，只要还有另一个已停止的 DeskUse 在运行，重启后它仍然有效：请在你自己启动的 DeskUse（`deskuse.exe serve --tunnel none`）的托盘菜单中选择**恢复 AI 控制**。见[保持掌控](../concepts/human-control.md)。
- **审批询问显示在 Windows 对话框中。** 审批默认关闭，所以高风险操作会无需确认直接执行。如果加上 `--strict-approvals`，每次执行高风险操作之前，电脑上都会弹出对话框询问你。对话框只能允许这一次或拒绝；“允许同类操作”只有控制台里才有。如果又加上 `--no-native-dialog`，就没有地方可以答复，每个高风险操作都会在 60 秒后以 `APPROVAL_TIMEOUT` 失败。
- **一次只执行一个工具调用。** 工具调用按到达的顺序逐个执行。只要有一个在等待，比如一个最多等待 `timeout_ms`（默认 30 秒）的 `shell_start`，或者一个高风险操作在等你审批、最多等 60 秒，后面的工具调用就都得等，包括状态查询。`ping` 之类的其他请求在此期间照常应答，客户端也可以[撤回调用](../concepts/human-control.md#taking-a-call-back)。在 HTTP 模式下，调用是并行执行的，只有桌面操作之间会互相等待。
- **服务器随客户端一起结束。** 如果在操作进行中关闭了启动服务器的应用，这个操作也会结束。
- **多个应用共用一个桌面。** 每个通过 stdio 使用 DeskUse 的应用都会启动自己的服务器。同一时间只有其中一个能使用鼠标、键盘、窗口或剪贴板。其他的要等它用完，最多等 45 秒；之后调用以 `TIMEOUT` 失败，什么都不会执行。查看屏幕不需要等待，大多数[在后台](../guides/work-in-background.md)工作的调用也不需要。
- **一个快捷键停下所有服务器。** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 会停下桌面上的每个 DeskUse，不论它是由哪个应用启动的；你自己启动的 DeskUse 的托盘菜单中的**紧急停止**和控制台中的**停止**也一样。按一次**恢复**，从同一个 `deskuse.exe` 文件运行的服务器就全部继续；从另一份程序运行的服务器会显示自己的状态条，上面有**恢复**按钮。状态条里的**停止**只停下这个状态条所属的服务器。如果快捷键被其他类型的程序占用，它只在 AI 工作期间以及之后的一分钟内能让 AI 停下。
- **共用设置。** 不加 `--config` 时，stdio 进程读取的 `config.json` 和 `policy.yaml` 与 HTTP 服务器相同（在 `%LOCALAPPDATA%\DeskUse` 里），首次运行时会创建它们。你在 HTTP 服务器的控制台中更改的无需重启的设置，例如“只看不动”、浮层或是否优先在后台工作，对 stdio 进程也会立即生效。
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
