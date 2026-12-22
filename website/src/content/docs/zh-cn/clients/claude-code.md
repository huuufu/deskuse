---
title: "让 Claude Code 控制 Windows 电脑：MCP 配置教程"
description: "用一条命令接入 DeskUse，让 Claude Code 控制 Windows 电脑：屏幕、鼠标、键盘、Shell 和文件。"
sidebar:
  label: Claude Code
  order: 10
---

要让 Claude Code 控制你的 Windows 桌面，只需运行一次 `C:\Tools\deskuse\deskuse.exe connect claude-code`；此后 Claude Code 会在需要时自动启动 DeskUse，这是一款在 Windows 上实现 Computer Use（让 AI 操作电脑）的 MCP 服务器。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Claude Code 对接 DeskUse 做过端到端测试。
- **配置格式：** 高可信度，取自厂商文档。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [Connect Claude Code to tools via MCP](https://code.claude.com/docs/en/mcp)
:::

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新启动 Claude Code：

```powershell
C:\Tools\deskuse\deskuse.exe connect claude-code
```

它运行的是 Claude Code 自己的命令，也就是下面第 1 步中的那条，对你的所有项目生效。之后在 Claude Code 中输入 `/mcp`，列表中的 `deskuse` 应显示为已连接。这个命令会改动什么、怎样撤销，见 [`connect`](../reference/cli.md#connect)。

### 手动配置

1. 在命令提示符（`cmd`）中运行：

   ```cmd
   claude mcp add --transport stdio --scope user deskuse -- "C:\Tools\deskuse\deskuse.exe" serve --stdio
   ```

   `--` 之前的内容都是给 Claude Code 的选项；`--` 之后的内容是 Claude Code 要运行的命令，会原样传过去。如果没有 `--`，Claude Code 会把 `--stdio` 当成它自己的选项来解析。

   `--scope user` 让这个服务器在所有项目中可用，并保存在 `~/.claude.json` 里。不写这个选项（即作用域 `local`），则只为当前项目添加；用 `--scope project` 则会写入项目的 `.mcp.json`，供所有使用该项目的人共用。

2. 检查保存下来的内容：

   ```cmd
   claude mcp get deskuse
   ```

   命令必须是 `deskuse.exe` 的完整路径，参数必须是 `serve --stdio`。如果不对，用 `claude mcp remove deskuse` 删除这一项，改用[项目文件](#project-file-instead-of-a-command)，这种方式不受 Shell 如何传递 `--` 的影响。

3. 启动 Claude Code（`claude`），输入 `/mcp`。列表中的 `deskuse` 应显示为已连接。

### 用项目文件代替命令

要在项目里共享这套配置，把下面的内容放进项目根目录的 `.mcp.json`：

```json title=".mcp.json"
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

这个路径只适用于你自己的电脑，所以每个使用该文件的人都需要把程序放在同一个文件夹里。对于项目文件里的服务器，Claude Code 会先请你批准，然后才启动它们。

## 远程配置（HTTPS + OAuth）

只有当 Claude Code 需要访问另一台电脑上的 DeskUse 时才需要这一节。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 添加这个地址：

   ```powershell
   claude mcp add --transport http deskuse https://<name>.<tailnet>.ts.net/mcp
   ```

   把地址换成你自己的 MCP 地址。

3. 登录：在 Claude Code 会话中输入 `/mcp` 并选择这个服务器，或者在 Shell 中运行 `claude mcp login deskuse`。

4. 浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

Claude Code 会自动向服务器注册（动态客户端注册，Dynamic Client Registration），回调地址的形式是 `http://localhost:<port>/callback`。服务器接受环回地址上的 `http://` 回调，所以不需要额外配置。以上根据服务器代码推导，未做端到端运行。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Claude 应该调用 `deskuse` 工具，执行观测或列出窗口的操作，并描述结果。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在 `--stdio` 后面加上 `--full-tools`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Claude Code 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

### 这里会碰到的 Claude Code 限制

- **输出大小。** Claude Code 默认把 MCP 工具的输出限制在 25,000 个 token 以内（`MAX_MCP_OUTPUT_TOKENS`），包含图片的结果同样受这个上限约束。每次观测，以及默认情况下的每次点击、输入或按键操作，都会返回一张截图，所以请让 `capture.max_image_edge` 保持默认值。见[配置参考](../reference/config.md)。
- **启动超时。** `MCP_TIMEOUT` 设置 Claude Code 等待服务器启动的时长，单位是毫秒（`MCP_TIMEOUT=10000` 就是 10 秒）。
- **工具超时。** `MCP_TOOL_TIMEOUT` 设置所有工具调用的时限（不设置时约为 28 小时）。在服务器的 `.mcp.json` 条目里写一个以毫秒为单位的 `"timeout"` 值，可以为该服务器覆盖这个设置。
- **远程响应** 超过 16 MiB 会失败。
- `claude mcp add-from-claude-desktop` 只能在 macOS 和 WSL 上使用，所以无法复制原生 Windows 版 Claude Desktop 的配置。

## 问题排查

### `Failed to connect`

`claude mcp list` 会显示这个状态，后面跟着原因。在终端里自己运行同一条命令，就能看到服务器自身的错误输出：

```powershell
C:\Tools\deskuse\deskuse.exe serve --stdio
```

如果程序能启动，它会输出几行日志，然后等待输入；按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束它。如果启动不了，提示信息会告诉你原因。

### `spawn … ENOENT`

这通常表示在 Claude Code 尝试的路径上找不到程序（`ENOENT` 的意思是“没有这个文件或目录”；Claude Code 的文档在一个相关场景中，用 `spawn claude ENOENT` 表示可执行文件路径写错）。用 `claude mcp get deskuse` 检查路径。它必须是绝对路径，而且必须指向 `deskuse.exe` 本身，而不是它所在的文件夹。如果你移动过程序，请用新文件夹里的 `deskuse.exe` 再运行一次 `connect claude-code`。

### Claude 因 `USER_CONTROL` 或 `EMERGENCY_STOPPED` 而停下

在 Claude 点击或输入的过程中你碰了鼠标或键盘，或者按下了紧急停止快捷键。按屏幕顶部状态条里的**恢复**。如果是你的输入造成的暂停，等你空闲满 10 秒，控制权也会自动交还给 AI；在此期间调用会一直等着，然后以 `CONTROL_RETURNED` 结束，Claude 会重新查看屏幕。如果你关闭了状态条，或者用 `--no-guards` 启动了服务器，就需要重启服务器：输入 `/mcp` 并重新连接 `deskuse`，或者重启 Claude Code。如果其他正在运行的 DeskUse 副本也处于同一次紧急停止中，重启不会结束这次停止。见 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。

### 中止单个操作

按 <kbd>Esc</kbd> 会撤回正在运行的调用。DeskUse 很快就会结束这个操作，并松开所有按键和鼠标按钮；已经点击或输入的内容会保留。见[撤回调用](../concepts/human-control.md#taking-a-call-back)。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Claude Desktop 和 claude.ai](./claude-desktop.md) · [Codex](./codex.md) · [快速开始](../start/quickstart.md)
