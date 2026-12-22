---
title: "快速开始：Windows MCP 安装与配置教程"
description: "Windows MCP 安装配置：下载 DeskUse，运行 doctor 检查，在 Claude Code、Cursor 或 Codex 里加一段配置。无需隧道和账号。"
sidebar:
  label: "快速开始"
  order: 20
---

要让 Claude Code、Cursor、Codex 这类本机 AI 客户端控制你的 Windows 电脑，只需把 DeskUse 解压到一个文件夹，用 `deskuse.exe doctor` 检查电脑，再在客户端的 MCP 配置里加一条运行 `deskuse.exe serve --stdio` 的配置。

本页配置的是本机（stdio）连接：服务器由客户端自己启动，不涉及账号、隧道，也不开放端口。Gemini 应用和其他云端应用请看[远程访问](../guides/remote-access.md)。

## 开始之前

- 一台 Windows 电脑。DeskUse 在 Windows 11 上开发；Windows 10 未测试。
- 一个在这台电脑上运行的 MCP 客户端，例如 Claude Code、Cursor 或 Codex。
- 关于下载：程序没有做代码签名，所以第一次运行时 Windows 可能会显示“Windows 已保护你的电脑”。见[运行未签名的程序](../help/smartscreen.md)。
- 请用一台可以放心折腾的电脑。默认情况下，AI 可以无需确认直接执行高风险操作（见[刚才发生了什么](#what-just-happened)）。

## 1. 下载并解压

1. 打开 [Releases 页面](https://github.com/huuufu/deskuse/releases)，从最新版本里下载 Windows 版 zip（`DeskUse-v<version>-win64-universal.zip`）和 `SHA256SUMS`。如果 Releases 页面是空的，说明第一个版本还没有发布，请改为[从源码构建](../guides/build-from-source.md)。
2. 用 `SHA256SUMS` 校验 zip。步骤见[安装：校验下载的文件](./install.md#verify-the-download)。
3. 解压到一个普通文件夹，例如 `C:\Tools\deskuse`。所有文件放在一起，不要拆开。

不要解压到 `%LOCALAPPDATA%\DeskUse`。那是服务器的数据目录：里面存着它的密钥，服务器也不允许 AI 在那里操作。

本页后面都使用 `C:\Tools\deskuse\deskuse.exe` 这个路径。如果你选了别的文件夹，请相应修改。

## 2. 检查电脑

打开 PowerShell，运行：

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

`doctor` 会输出一份 JSON 报告，不改动任何东西。下面是删减后的示例：

```json
{
  "autonomous_mode": true,
  "compact_tool_mode": true,
  "elevated_admin": false,
  "monitors": [
    { "index": 0, "is_primary": true, "rect": { "bottom": 1080, "left": 0, "right": 1920, "top": 0 }, "scale_factor": 1.0 }
  ],
  "monitors_count": 1,
  "version": "2.2.0",
  "visible_windows_count": 12,
  "winrt_ocr_available": true
}
```

重点看这几个字段：

| 字段 | 检查什么 |
|---|---|
| `monitors` / `monitors_count` | 是否找到了你的屏幕。`monitors` 中的每一项都会显示屏幕的位置和尺寸（`rect`）以及缩放比例。 |
| `winrt_ocr_available` | `true` 表示 UI Automation 读不到的文字可以交给 Windows OCR。它只能识别你的 Windows 用户已安装的语言。 |
| `elevated_admin` | `true` 表示你是以管理员身份运行的。这样 AI 运行的任何东西也都会拥有管理员权限；用普通的、未提权的会话更安全。 |
| `autonomous_mode` | 默认是 `true`：审批提示处于关闭状态。 |

报告里还有 Tailscale、`cloudflared` 和 Chrome 的检查结果。这些只和远程访问及 Chrome 工具有关，现在可以先不管。[命令行参考](../reference/cli.md)列出了所有字段。

## 3. 通过 stdio 连接客户端

在下面选择你的客户端。每段配置都用 `serve --stdio` 启动服务器。这些配置依据各厂商文档中的格式编写，尚未做过端到端测试。链接的客户端页面里有详细说明、其他客户端和已知问题。

### Claude Code

在命令提示符（`cmd`）中运行：

```cmd
claude mcp add --transport stdio --scope user deskuse -- "C:\Tools\deskuse\deskuse.exe" serve --stdio
```

`--` 表示 Claude Code 自己的选项到此结束，这样 `--stdio` 才会传给服务器。用 `claude mcp get deskuse` 查看保存下来的配置：命令必须是 `deskuse.exe` 的完整路径，参数必须是 `serve --stdio`。如果不对，用 `claude mcp remove deskuse` 删掉这条配置，改用[项目配置文件](../clients/claude-code.md#project-file-instead-of-a-command)。详见 [Claude Code](../clients/claude-code.md)。

### Cursor

把下面这段加到 `~/.cursor/mcp.json`（所有项目）或 `.cursor/mcp.json`（单个项目）中：

```json title="~/.cursor/mcp.json"
{
  "mcpServers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

JSON 中的反斜杠必须写两个。详见 [Cursor](../clients/cursor.md)。

### Codex

把下面这段加到 `~/.codex/config.toml` 中：

```toml title="~/.codex/config.toml"
[mcp_servers.deskuse]
command = 'C:\Tools\deskuse\deskuse.exe'
args = ["serve", "--stdio"]
tool_timeout_sec = 120
```

在 TOML 中，单引号能让 Windows 路径按原样保留。详见 [Codex](../clients/codex.md)。

### 其他客户端

同样的命令和参数适用于任何能启动本地程序的 MCP 客户端。VS Code、Gemini CLI、Antigravity、Cline 等客户端见[连接 AI 客户端](../clients/index.md)。

## 4. 试一个安全的小任务

1. 重启或重新加载客户端，让它启动服务器。
2. 提问：

   ```text wrap
   List my open windows and describe the screen. Do not click anything.
   ```

   模型会观测屏幕并回答，不会点击或输入任何东西。
3. 然后试一个小操作：

   ```text wrap
   Open Notepad and type "Hello from my AI client".
   ```

   它操作期间，屏幕顶部的状态条会说明正在发生什么。如果你中途碰了鼠标或键盘，AI 会让出控制权，等你空闲满 10 秒后再继续。

[第一次使用](./first-task.md)会带你一步步试一遍：按名称和编号使用控件、输入、运行命令以及让 AI 停下。

## 刚才发生了什么

- **客户端只看到了一个工具 `deskuse`。** 所有操作都通过它完成。启动服务器时加上 `--full-tools`，则会列出 41 个工具：`deskuse` 加上 40 个细分工具。
- **一张截图发给了你的 AI 客户端。** 每次观测，以及每次点击、输入或其他屏幕操作的结果，都附带一张屏幕图片，它会发给你的客户端及其模型提供商。密码管理器窗口在每张图片中都会被涂黑；密码框在观测截图中会被涂黑，多数情况下在操作后的截图中也会被涂黑（某次操作刚结束时才出现的登录表单，仍可能在那一张图片里露出来）。其他能看到的内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。
- **审批默认关闭。** 策略判定为高风险的操作，例如点击“删除”按钮或运行 `Remove-Item`，会无需确认直接执行。`--strict-approvals` 可以开启审批提示，但在 stdio 模式下无法回应（见下文）。完整的默认行为见[安全模型](../concepts/security-model.md)。
- **<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 可以让它停下。** 紧急停止后，除状态查询外的所有工具调用都会被拒绝，AI 启动的 Shell 会话也会被结束。要让 AI 继续，按屏幕顶部状态条里的**恢复**。

:::caution[stdio 模式的限制]
stdio 模式下没有控制台，也没有托盘图标。这意味着：

- **只能在状态条里恢复。** 紧急停止之后，按屏幕顶部状态条里的**恢复**。如果你关闭了状态条，或者用 `--no-guards` 启动服务器，则需要重启客户端，让它重新启动服务器。
- **没有审批提示。** 加上 `--strict-approvals` 时，每个高风险操作都会等待 60 秒，然后以 `APPROVAL_TIMEOUT` 失败。
- **快捷键可能被另一个副本占用。** 如果 DeskUse 已经在托盘中运行，<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 归那个副本所有，按下它停下的是托盘里的副本，而不是客户端启动的那个。如果想让快捷键作用于客户端启动的副本，请先退出托盘里的副本。

完整列表见[连接 AI 客户端](../clients/index.md)。
:::

## 下一步

- [远程访问](../guides/remote-access.md)：从 Gemini 应用或其他云端应用访问这台电脑。
- [严格审批模式](../guides/strict-approvals.md)：在对话框中确认高风险操作（HTTP 模式）。
- [安全模型](../concepts/security-model.md)：哪些操作 AI 可以无需确认直接执行。
- [安装](./install.md)：zip 里有什么、文件放在哪里、启动服务器的其他方式。
