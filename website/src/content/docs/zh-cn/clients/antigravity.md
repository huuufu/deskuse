---
title: "Antigravity MCP 配置：连接 Windows Computer Use 服务器"
description: "Antigravity MCP 配置：在 CLI 或 IDE 的 mcp_config.json 中添加 DeskUse，用本地命令或 HTTPS 的 serverUrl 接入。"
sidebar:
  label: Antigravity
  order: 80
---

要把 Antigravity 连接到一个 Windows Computer Use（让 AI 操作电脑）MCP 服务器，运行 `C:\Tools\deskuse\deskuse.exe connect antigravity`，然后重新加载它的 MCP 服务器。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Antigravity 对接 DeskUse 做过端到端测试。
- **配置格式：** 中高可信度，取自厂商文档。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [Antigravity: MCP](https://antigravity.google/docs/mcp?tab=cli)
:::

根据 Gemini CLI 的文档，2026-06-18 起，Antigravity CLI 已为免费用户和 Google One 用户取代 Gemini CLI。两者使用的文件和键都不同；Gemini CLI 的配置见 [Gemini CLI](./gemini-cli.md)。DeskUse 是独立项目，与 Google 无关联，非官方项目。

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新加载 MCP 服务器（见下面的第 3 步）：

```powershell
C:\Tools\deskuse\deskuse.exe connect antigravity
```

它会把第 2 步中的条目加进 `~/.gemini/config/mcp_config.json`，文件中的其他内容保持不变。CLI 和 IDE 在所有项目中都会读取这个文件。Antigravity App 可能使用另一个文件，第 1 步说明了怎样找到它。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

### 手动配置

1. 找到配置文件：

   | 适用范围 | 文件 |
   | --- | --- |
   | Antigravity CLI 和 IDE，所有项目 | `~/.gemini/config/mcp_config.json`，也就是 `%USERPROFILE%\.gemini\config\mcp_config.json` |
   | CLI 和 IDE，单个工作区 | 工作区文件夹里的 `.agents\mcp_config.json` |
   | Antigravity App | 使用 **MCP Servers** 区域标题栏中的 **Copy Config File Path** |

   在 IDE 中，也可以打开智能体侧边面板顶部的 **…** 菜单，选择 **MCP Servers**，再选 **Manage MCP Servers** 和 **View raw config**。

2. 添加条目。如果文件里已经有 `mcpServers` 对象，就把 `deskuse` 加到里面。

   ```json title="%USERPROFILE%\\.gemini\config\mcp_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. 重新加载：
   - **CLI：** 输入 `/mcp` 并按 <kbd>Enter</kbd>。弹出的界面会显示服务器状态，可以重新加载配置，也能查看连接日志。
   - **App：** 依次打开 **Customizations**、**Installed**、**MCP Servers**，然后对该服务器使用 **More actions**（⋮）> **Restart**。

Antigravity 最多等待 300 秒让服务器完成连接并列出工具，每次工具调用最多等待 180 秒。在条目上设置一个正数 `timeoutSeconds`，会同时替换这两个时限。

## 远程配置（HTTPS + OAuth）

只有当 Antigravity 需要访问另一台电脑上的 DeskUse 时才需要这一节。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 用 `serverUrl` 添加服务器。Antigravity 不支持 `httpUrl`（Gemini CLI 的键），并且要求使用 Streamable HTTP，而 DeskUse 用的正是这种方式。

   ```json title="%USERPROFILE%\\.gemini\config\mcp_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "serverUrl": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. Antigravity 开始登录时，浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

Antigravity 按以下顺序选择客户端凭据：先用你手动配置的客户端，其次在服务器支持时用 Client ID Metadata Document（客户端 ID 元数据文档），最后用动态客户端注册（Dynamic Client Registration）。DeskUse 只提供动态客户端注册，所以 Antigravity 预计会一路退到这种方式。在 App、CLI 和 IDE 上，它的重定向 URI 都是 `https://antigravity.google/oauth-callback`：这是 Antigravity 自己网站上的一个页面，不是你电脑上的地址，你在授权页面上作答后，浏览器会跳转到这里。服务器接受任何已注册的 `https://` 重定向 URI。以上根据厂商页面和服务器代码推导，未做端到端运行。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

默认情况下，Antigravity 以 Ask 模式运行 MCP 工具，每次调用前都会询问你，除非你的权限策略里有针对该工具或其服务器的规则。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Antigravity 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

## 问题排查

### 服务器连不上

1. 打开 `/mcp`（CLI）或 MCP Servers 区域（App），查看连接日志。
2. 检查路径里的每个反斜杠是否都写成了两个，路径是否为绝对路径。
3. 自己运行一遍命令，查看它的错误输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。

### 用 `httpUrl` 写的远程条目不起作用

Antigravity 不支持 `httpUrl`。把这个键改名为 `serverUrl`。

### `unknown or unregistered client_id`

浏览器显示的不是授权页面，而是 DeskUse 的“这个连接请求没有被接受”页面，这段文字出现在“服务器返回的信息”下面。这表示客户端没有先通过动态客户端注册完成注册。请连同出现问题前的操作步骤一起报告：见[报告你的结果](./index.md#report-your-result)。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Gemini CLI](./gemini-cli.md) · [Gemini 应用](./gemini-app.md) · [快速开始](../start/quickstart.md)
