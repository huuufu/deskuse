---
title: "VS Code 和 GitHub Copilot MCP 配置：添加 Windows Computer Use 服务器"
description: "VS Code Copilot MCP 配置：在 mcp-config.json 或 .vscode/mcp.json 中为 GitHub Copilot 添加 DeskUse，支持 stdio 和 HTTPS。"
sidebar:
  label: VS Code（GitHub Copilot）
  order: 40
---

要为 VS Code 中的 GitHub Copilot 添加一个 Windows Computer Use（让 AI 操作电脑）MCP 服务器，运行 `C:\Tools\deskuse\deskuse.exe connect vscode`，然后重新启动 VS Code。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 VS Code 加 GitHub Copilot 对接 DeskUse 做过端到端测试。
- **配置格式：** 高可信度，取自厂商文档。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03（厂商参考页面的日期为 2026-12-02）
- **厂商文档：** [MCP configuration reference](https://code.visualstudio.com/docs/agents/reference/mcp-configuration) 和 [Add and manage MCP servers](https://code.visualstudio.com/docs/copilot/customization/mcp-servers)
:::

VS Code 现在有两处可以配置 MCP 服务器。**Copilot harness** 读取带 `mcpServers` 键的 `~/.copilot/mcp-config.json`，应该用这一个。较早的 **Local harness** 读取带 `servers` 键的 `.vscode/mcp.json` 和用户配置文件（profile）里的 `mcp.json`；Microsoft 已将其弃用，并计划在 2027 年 2 月移除。

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新启动 VS Code：

```powershell
C:\Tools\deskuse\deskuse.exe connect vscode
```

它会把[直接编辑文件](#by-editing-the-file)一节给出的条目加进 `~/.copilot/mcp-config.json`，也就是 Copilot harness 使用的文件，其中的其他内容保持不变。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

接下来的几节是手动配置的几种方法，选其中一种即可。

### 使用引导式配置

1. 打开命令面板（<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>），运行 **MCP: Add Server**。
2. 选择 **Command (stdio)**，输入命令：`C:\Tools\deskuse\deskuse.exe serve --stdio`。
3. 输入服务器 ID `deskuse`。
4. 作用域选 **Global**，目标位置选 **Copilot Global**。

也可以从 **Chat: Open Customizations** 开始：选择 Copilot harness，打开 **MCP Servers**，再用 **Add Server**（**User** 分组里的加号控件）。

### 直接编辑文件

打开或新建 `~/.copilot/mcp-config.json`，也就是 `%USERPROFILE%\.copilot\mcp-config.json`（如果你设置了 `COPILOT_HOME` 环境变量，则是该变量所指文件夹里的 `mcp-config.json`）。在 `mcpServers` 里添加条目：

```json title="%USERPROFILE%\\.copilot\mcp-config.json"
{
  "mcpServers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"],
      "tools": ["*"]
    }
  }
}
```

`"tools": ["*"]` 会开放服务器列出的所有工具。默认情况下只有统一工具 `deskuse` 这一个。

### 工作区文件（实验性）

工作区根目录下的 `.mcp.json` 文件使用同样的 `mcpServers` 结构。VS Code 把它标为实验性功能，只有在开启 `chat.mcp.workspaceRootConfig.enabled` 设置时，引导式配置才会提供这个选项。

### 旧版 `.vscode/mcp.json`

如果你还在使用 Local harness，这个文件使用 `servers` 键：

```json title=".vscode/mcp.json"
{
  "servers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

Copilot harness 不会直接读取这个文件；VS Code 可以把其中符合条件的条目转给它。`code --add-mcp` 写入的也是这种旧格式。新配置请优先使用 `mcp-config.json`。

## 远程配置（HTTPS + OAuth）

只有当 VS Code 需要访问另一台电脑上的 DeskUse 时才需要这一节。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 添加一个 HTTP 条目。在引导式配置中选择 **HTTP (HTTP or Server-Sent Events)** 并输入地址。如果直接编辑文件：

   ```json title="%USERPROFILE%\\.copilot\mcp-config.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "http",
         "url": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. VS Code 显示 **Authenticate** 操作时，执行它。浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

未核实：VS Code 的参考页面没有说明它是否使用动态客户端注册（Dynamic Client Registration），而 DeskUse 提供的正是这种方式。如果登录失败，目前受支持的做法是上面的 stdio 配置。`oauthClientId` 字段用于已预先注册客户端的服务器，这里不需要。

## 安全的第一条提示词

在 Copilot Chat 中，先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

VS Code 可能会在启动服务器前请你信任它，并请你批准工具调用；这些提示来自 VS Code，而不是 DeskUse。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Copilot 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

## 问题排查

### 服务器没有启动

1. 运行 **MCP: List Servers**，打开 `deskuse` 的控件。被禁用的服务器不会启动。
2. 检查路径里的每个反斜杠是否都写成了两个，路径是否为绝对路径。
3. 自己运行一遍命令，查看它的错误输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。

### 服务器写在 `.vscode/mcp.json` 里，但 Copilot 不用它

`.vscode/mcp.json` 属于已弃用的 Local harness。把条目移到 `~/.copilot/mcp-config.json`，放在 `mcpServers` 键下（而不是 `servers`），并像上面的示例一样加上 `"tools": ["*"]`。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Cursor](./cursor.md) · [Cline](./cline.md) · [快速开始](../start/quickstart.md)
