---
title: "Claude Desktop 和 claude.ai：让 Claude 控制 Windows 电脑"
description: "Claude Desktop 控制电脑：用 claude_desktop_config.json 本地接入 DeskUse；claude.ai 则通过 HTTPS 和 OAuth 添加为自定义连接器。"
sidebar:
  label: Claude Desktop 和 claude.ai
  order: 20
---

要让 Claude Desktop 操作你的 Windows 电脑，运行 `C:\Tools\deskuse\deskuse.exe connect claude-desktop` 并重启应用；要在 claude.ai 上使用，把你的 DeskUse HTTPS 地址添加为自定义连接器。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Claude Desktop 或 claude.ai 对接 DeskUse 做过端到端测试。
- **配置格式：** 高可信度，取自厂商文档。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)（Claude Desktop）和 [Add a connector that isn't in the directory](https://claude.com/docs/connectors/custom/remote-mcp)（claude.ai）
:::

| 你使用的是 | 连接方式 | 对应章节 |
| --- | --- | --- |
| 同一台 Windows 电脑上的 Claude Desktop | 本地（stdio） | [本地配置](#local-setup-claude-desktop) |
| 浏览器里的 claude.ai，或服务器在另一台电脑上的 Claude Desktop | 远程自定义连接器 | [远程配置](#remote-setup-claudeai-custom-connector) |

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（Claude Desktop）

运行下面的命令，然后彻底退出 Claude Desktop，再重新启动（见下面的第 3 步）：

```powershell
C:\Tools\deskuse\deskuse.exe connect claude-desktop
```

它会把第 2 步中的条目加进 `%APPDATA%\Claude\claude_desktop_config.json`，文件中的其他内容保持不变。第 4 步说明怎样确认服务器已经出现。如果应用是以软件包（MSIX，例如 Microsoft Store 版本）安装的，并且有这个文件自己的一份副本，条目会加到那份副本里。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

### 手动配置

1. 在 Claude Desktop 中，从应用菜单（不是聊天里的账号设置）打开 **Settings**（设置），选择 **Developer**（开发者），再选 **Edit Config**（编辑配置）。这会打开或新建 `%APPDATA%\Claude\claude_desktop_config.json`。
2. 添加 `deskuse` 条目。如果文件里已经有 `mcpServers` 对象，就把条目加到它里面，不要整个替换文件。

   ```json title="%APPDATA%\Claude\claude_desktop_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. 保存文件，然后彻底退出 Claude Desktop（关闭窗口后它可能仍在运行；如果通知区域里有它的图标，请从那里退出），再重新启动。它只在启动时读取这个文件。
4. 在聊天中，打开消息框左下角的 **Add files, connectors, and more** 菜单，指向 **Connectors**，选择 **Manage connectors**。列表中应能看到 `deskuse` 及其工具。

Claude Desktop 把 MCP 日志写在 `%APPDATA%\Claude\logs`：`mcp.log` 记录连接问题，`mcp-server-deskuse.log` 记录服务器自身的输出。在 PowerShell 中显示它们：

```powershell
type "$env:AppData\Claude\logs\mcp*.log"
```

:::caution[Microsoft Store 和 MSIX 安装]
2026 年的一些社区反馈称，以 MSIX 包安装的 Claude Desktop 可能从 `%LOCALAPPDATA%\Packages\Claude_<id>\LocalCache\Roaming\Claude\` 下的一份副本读取配置，而不是从 `%APPDATA%\Claude\` 读取。只要这份副本存在，`deskuse connect` 就会使用它；我们还没有用应用本身试过。如果彻底重启后服务器仍未出现，请检查这两个文件。
:::

## 远程配置（claude.ai 自定义连接器）

添加自定义连接器后，Claude 会从 Anthropic 的云端连接服务器，而不是从你的电脑连接。所以这个地址必须能从公网通过 443 端口的 HTTPS 访问到。DeskUse 可以配置的 Tailscale Funnel 地址满足这一要求。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 如果你是 Free、Pro、Max 或 Ultra 套餐，打开 [Connectors 目录](https://claude.ai/customize/connectors)，选择 **Add**，再选 **Add custom connector**。在 Team 和 Enterprise 套餐中，由 Owner（所有者）在 **Organization settings > Connectors** 下添加自定义连接器，成员再用自己的账号连接。
3. 输入名称和 MCP 服务器地址，例如 `https://<name>.<tailnet>.ts.net/mcp`，然后点击 **Continue**。
4. 在 **OAuth client** 下选择 **Register automatically**（自动注册）。Claude 可能会预先选中某个选项并标为 **Detected**；如果预选的不是 **Register automatically**，请改过来。**Request headers** 留空。
5. 点击 **Add**，再点击 **Connect**。

6. 浏览器会新开一个标签页，打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

为什么选 **Register automatically**：DeskUse 提供的是动态客户端注册（Dynamic Client Registration），不支持 Client ID Metadata Documents（客户端 ID 元数据文档），而 **Use Claude's published identity** 依赖的正是后者。选了那个选项，登录预计会失败。以上根据服务器代码推导，未做端到端运行。

在 Claude 的设置里，连接器添加后就不能再修改认证方式。要修改，只能删除连接器后重新添加。

Free 套餐可以添加一个自定义连接器。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Claude 应该调用 `deskuse` 工具，执行观测或列出窗口的操作，并描述结果。Claude 会请你批准工具调用；这个提示来自 Claude，而不是 DeskUse。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`（远程服务器则在启动时加上 `--full-tools`）。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。远程服务器则有控制台和托盘，里面有恢复的控件。
- 服务器观测到的内容，包括截图，都会发给 Claude 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

### 这不是 Claude 内置的 Computer Use

Claude Desktop 有自己的 Computer Use（让 AI 操作电脑）功能。DeskUse 是一个独立的 MCP 服务器：可以配合多种客户端使用，在同一个工具里还提供 Shell、文件和文档工具，并且可以远程访问。两者各自能做什么，见[内置 Computer Use 与 MCP 服务器对比](../compare/built-in-computer-use.md)。DeskUse 是独立项目，与 Anthropic 没有关联。

### 桌面扩展（`.mcpb`）

Claude Desktop 可以在 **Settings > Desktop app > Extensions** 下通过 `.mcpb` 文件安装本地服务器。DeskUse 的每个版本在构建时都会附带一个扩展包 `deskuse-v<version>-win64.mcpb`，作为发布资产提供。它以 stdio 模式运行服务器，没有代码签名，在 Claude Desktop 中安装它的过程未测试。有文档说明的方式是上面的配置文件。

## 问题排查

### Claude Desktop 里没有出现这个服务器

1. 彻底退出 Claude Desktop，再重新启动。
2. 检查文件是不是有效的 JSON，路径里的每个反斜杠是否都写成了两个。
3. 检查路径是否为绝对路径，并且指向 `deskuse.exe`。
4. 阅读 `%APPDATA%\Claude\logs` 中的 `mcp.log` 和 `mcp-server-deskuse.log`。
5. 自己运行一遍命令，查看它的错误输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。
6. 如果是 MSIX 安装，请看上面的注意框。

### `unknown or unregistered client_id`

浏览器显示的不是授权页面，而是 DeskUse 的“这个连接请求没有被接受”页面，这段文字出现在“服务器返回的信息”下面。这表示客户端没有通过动态客户端注册来注册，例如因为选了 **Use Claude's published identity**。删除连接器，再选 **Register automatically** 重新添加。

### 连接器连不上服务器

Claude 是从 Anthropic 的云端连接的，所以 `localhost`、`127.0.0.1` 或局域网地址都不行。用手机在移动数据网络下打开 `https://<name>.<tailnet>.ts.net/health`；如果没有响应，说明隧道还没就绪。见[远程访问](../guides/remote-access.md)。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Claude Code](./claude-code.md) · [Gemini 应用](./gemini-app.md) · [远程认证](../concepts/remote-auth.md)
