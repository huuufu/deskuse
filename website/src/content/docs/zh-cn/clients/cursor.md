---
title: "Cursor MCP 配置：让 Cursor 操作 Windows 桌面"
description: "Cursor MCP 配置：在 mcp.json 中加入 DeskUse，让智能体操作 Windows 应用，含 stdio 和远程 HTTPS。"
sidebar:
  label: Cursor（Grok Build）
  order: 30
---

要让 Cursor 操作 Windows 应用，运行 `C:\Tools\deskuse\deskuse.exe connect cursor`，然后重新启动 Cursor。

:::caution[Cursor 的文档现在以“Grok Build”为名]
Cursor 的 MCP 文档现在会跳转到 `docs.grok.com`，并把产品称为“Grok Build”。配置文件仍然使用 `.cursor` 文件夹和 `mcp.json` 这个文件名。产品名称、菜单和路径还可能再变；如果有对不上的地方，请查看下面的厂商页面。
:::

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Cursor（Grok Build）对接 DeskUse 做过端到端测试。
- **配置格式：** 中等可信度，取自厂商文档；该产品正在改名。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [Grok Build: MCP](https://docs.grok.com/build/agents-window/mcp)
:::

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新启动 Cursor：

```powershell
C:\Tools\deskuse\deskuse.exe connect cursor
```

它会把下面给出的条目加进 `~/.cursor/mcp.json`，对所有项目生效，文件中的其他内容保持不变。之后在侧边栏打开 **Customize**，确认 `deskuse` 的开关是打开的。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

### 手动配置

1. 打开或新建配置文件：
   - 用于所有项目：`~/.cursor/mcp.json`，也就是 `%USERPROFILE%\.cursor\mcp.json`；
   - 只用于一个项目：项目文件夹里的 `.cursor\mcp.json`。
2. 添加 `deskuse` 条目。如果文件里已经有 `mcpServers` 对象，就把条目加到它里面。

   ```json title="%USERPROFILE%\\.cursor\mcp.json"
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

   厂商的字段表把 `"type": "stdio"` 列为必填项，所以请保留它。`command` 必须在 `PATH` 中能找到，或者写完整路径。

3. 在侧边栏打开 **Customize**，找到 `deskuse`，确认它的开关是打开的。被禁用的服务器不会加载。

云端智能体（Cloud agents）不会读取 `~/.cursor/mcp.json`；这套配置适用于你电脑上的编辑器和终端应用。

DeskUse 没有一键安装链接。这种链接必须带上程序的绝对路径，而这个路径在每台电脑上都不一样；`connect` 会写入正确的路径。

## 远程配置（HTTPS + OAuth）

只有当 Cursor 需要访问另一台电脑上的 DeskUse 时才需要这一节。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 添加一个远程条目：

   ```json title="%USERPROFILE%\\.cursor\mcp.json"
   {
     "mcpServers": {
       "deskuse": {
         "url": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. Cursor 开始登录时，浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

Cursor 以公共客户端的身份通过动态客户端注册（Dynamic Client Registration）完成注册，并使用 PKCE。它的桌面端回调地址是 `http://localhost:8787/callback`；服务器接受环回地址上的 `http://` 回调。以上根据厂商页面和服务器代码推导，未做端到端运行。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

默认情况下，Cursor 在使用 MCP 工具之前会请你批准。智能体应该调用 `deskuse` 工具，执行观测或列出窗口的操作。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Cursor 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。
- Cursor 会把工具结果里的图片附到聊天中；模型会不会看这些图片，取决于你选的模型。

## 问题排查

### 在哪里看日志

按 <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>U</kbd> 打开输出（Output）面板，从下拉列表中选择 **MCP Logs**。这里会显示服务器的启动、每次工具调用和错误。

### Cursor MCP 超时，或工具调用显示“failed”

厂商没有给出 MCP 调用的超时时长，也没有说明相关设置。请按顺序检查：

1. **服务器没有启动。** 查看 **MCP Logs**。自己运行一遍命令，查看它的输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。常见原因是路径写错，或者 `mcp.json` 里用了单个反斜杠。
2. **操作在等待。** 耗时长的 Shell 命令或较长的 `wait` 可能会运行一段时间。让智能体把步骤拆短一些。
3. **AI 已被停下。** 紧急停止之后，所有操作都会被拒绝，直到你按下屏幕顶部状态条里的**恢复**。如果是你在操作进行中用了鼠标或键盘，等你空闲满 10 秒，控制权也会自动交还给 AI。见 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [VS Code（GitHub Copilot）](./vscode-copilot.md) · [Claude Code](./claude-code.md) · [快速开始](../start/quickstart.md)
