---
title: "Cline MCP 配置：让 Cline 操作 Windows 桌面"
description: "Cline MCP 配置：用 cline_mcp_settings.json 接入 DeskUse，远程端点须设置 type streamableHttp。"
sidebar:
  label: Cline
  order: 90
---

要让 Cline 控制你的 Windows 桌面，运行 `C:\Tools\deskuse\deskuse.exe connect cline`，然后重新启动 Cline。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Cline 对接 DeskUse 做过端到端测试。
- **配置格式：** 中高可信度，取自厂商文档。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [Configuring MCP servers](https://docs.cline.bot/mcp/configuring-mcp-servers)
:::

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新启动 Cline：

```powershell
C:\Tools\deskuse\deskuse.exe connect cline
```

它会把下面给出的条目加进 `~/.cline/data/settings/cline_mcp_settings.json`（如果设置了 `CLINE_MCP_SETTINGS_PATH`，则加进它指定的文件），文件中的其他内容保持不变。如果编辑器扩展中没有出现这个服务器，请手动配置。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

### 手动配置

1. 打开 `cline_mcp_settings.json`：
   - **在编辑器扩展中：** 在 Cline 面板顶部工具栏选择 MCP 服务器图标，打开 **Configure** 标签页，点击 **Configure MCP Servers**。
   - **Cline CLI：** 文件位于 `~/.cline/data/settings/cline_mcp_settings.json`，除非 `CLINE_MCP_SETTINGS_PATH` 环境变量指定了其他路径。
2. 在 `mcpServers` 里添加条目：

   ```json title="cline_mcp_settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"],
         "disabled": false,
         "autoApprove": []
       }
     }
   }
   ```

3. 保存文件。服务器会出现在 Cline 的 MCP 服务器列表中。

**一开始请让 `autoApprove` 保持为空。** 写进这里的每个名称，Cline 都会不经询问直接运行。DeskUse 自己的审批默认关闭，所以如果把唯一的工具 `deskuse` 写进 `autoApprove`，那么无论是点击、Shell 命令还是文件改动，都不会有任何环节先问你。

## 远程配置（HTTPS + OAuth）

只有当 Cline 需要访问另一台电脑上的 DeskUse 时才需要这一节。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 添加一个带 `"type": "streamableHttp"` 的远程条目：

   ```json title="cline_mcp_settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "streamableHttp",
         "url": "https://<name>.<tailnet>.ts.net/mcp",
         "disabled": false,
         "autoApprove": []
       }
     }
   }
   ```

   不要省略 `type`。没有它，Cline 会使用旧版 SSE 传输方式，而 DeskUse 不提供这种方式（对打开 SSE 流的请求，它会返回 `405 Method Not Allowed`）。在编辑器的 **Remote Servers** 标签页中，传输类型请选择 **Streamable HTTP**。

3. 登录。Cline 只为 CLI 写了 OAuth 的说明：运行 `cline mcp`，对该服务器使用 **Authorize OAuth**。浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

未核实：厂商页面没有说明编辑器扩展如何登录 OAuth 服务器，远程方式也还没有在 DeskUse 上试过。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

`autoApprove` 为空时，Cline 会在每次工具调用前询问你。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Cline 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

## 问题排查

### 服务器没有启动或没有响应

1. 检查路径里的每个反斜杠是否都写成了两个，路径是否为绝对路径。
2. 对无响应的服务器，在 Cline 的 MCP 设置中使用 **Restart**。
3. 自己运行一遍命令，查看它的错误输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。

### 工具调用超时

Cline 允许在它的 MCP 设置中设置请求超时；厂商页面没有给出字段名和默认值。耗时长的 Shell 命令可能会超过较短的超时时间。

### 远程服务器始终连不上

检查条目里是否有 `"type": "streamableHttp"`。没有它，Cline 会尝试使用 SSE。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [VS Code（GitHub Copilot）](./vscode-copilot.md) · [Cursor](./cursor.md) · [快速开始](../start/quickstart.md)
