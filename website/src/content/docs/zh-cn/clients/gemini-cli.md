---
title: "Gemini CLI MCP 配置教程：让 Gemini CLI 操作 Windows 桌面"
description: "Gemini CLI MCP 配置：用 settings.json 以 stdio 或 httpUrl 接入 DeskUse，附迁移到 Antigravity CLI 的说明。"
sidebar:
  label: Gemini CLI
  order: 70
---

要让 Gemini CLI 控制你的 Windows 桌面，运行 `C:\Tools\deskuse\deskuse.exe connect gemini-cli`，然后重新启动 Gemini CLI。

:::caution[Gemini CLI 与 Antigravity CLI]
Gemini CLI 自己的文档写道：“Unpaid tier and Google One users: Gemini CLI was replaced by Antigravity CLI on June 18th, 2026.”（免费用户和 Google One 用户：Gemini CLI 已于 2026 年 6 月 18 日被 Antigravity CLI 取代。）如果你属于这种情况，请改看 [Antigravity](./antigravity.md) 页面。Antigravity 使用的文件和键都不一样。
:::

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Gemini CLI 对接 DeskUse 做过端到端测试。
- **配置格式：** `settings.json` 写法为高可信度，取自厂商文档（该页面最后更新于 2026-10-06）。用 stdio 的 `gemini mcp add` 单行命令为低可信度，本页不采用。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [MCP servers with Gemini CLI](https://geminicli.com/docs/tools/mcp-server/)
:::

DeskUse 是独立项目，与 Google 无关联，非官方项目。

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新启动 Gemini CLI：

```powershell
C:\Tools\deskuse\deskuse.exe connect gemini-cli
```

它会把下面给出的条目加进 `~/.gemini/settings.json`，对所有项目生效，文件中的其他内容保持不变。之后在 Gemini CLI 中输入 `/mcp`，可以看到这个服务器和它的状态。如果 `settings.json` 中有注释，这个命令不会改动它，请手动添加条目。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

### 手动配置

1. 打开或新建 `~/.gemini/settings.json`，也就是 `%USERPROFILE%\.gemini\settings.json`，这样所有项目都能用。如果只用于一个项目，就用项目文件夹里的 `.gemini\settings.json`。
2. 添加条目。如果文件里已经有其他设置或 `mcpServers` 对象，就把 `deskuse` 加到里面；不要整个替换文件。

   ```json title="%USERPROFILE%\\.gemini\settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. 在项目文件夹中启动 Gemini CLI，输入 `/mcp`。它会显示每个服务器的状态和工具。在 Shell 中运行 `gemini mcp list` 也能看到同样的信息。

**为什么不用 `gemini mcp add`？** 它在文档中的写法是 `gemini mcp add [options] <name> <commandOrUrl> [args...]`，而页面上没有说明 `--` 分隔符。Gemini CLI 可能会把 `--stdio` 当成它自己的选项来解析。在有人确认这条单行命令可用之前，请使用上面的 JSON。

### 不受信任的文件夹中显示“Disconnected”

只有当前文件夹受信任时，Gemini CLI 才会测试并连接 stdio 服务器。在不受信任的文件夹中，`deskuse` 会显示为 Disconnected。在该文件夹中运行 `gemini trust`，或者从你已信任的文件夹启动 Gemini CLI。

## 远程配置（HTTPS + OAuth）

只有当 Gemini CLI 需要访问另一台电脑上的 DeskUse 时才需要这一节。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 用 `httpUrl` 添加服务器。Gemini CLI 用 `httpUrl` 表示 Streamable HTTP；用 `url` 则会选择较旧的 SSE 传输方式，而 DeskUse 不提供这种方式。

   ```json title="%USERPROFILE%\\.gemini\settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "httpUrl": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

   也可以在 Shell 中运行：`gemini mcp add -s user -t http deskuse https://<name>.<tailnet>.ts.net/mcp`。无论用哪种写法，都要把地址换成你自己的 MCP 地址。

3. 启动 Gemini CLI。服务器返回 401 时，Gemini CLI 会自动发现登录配置并完成自身注册（动态客户端注册，Dynamic Client Registration）。你也可以运行 `/mcp auth deskuse`。

4. 浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

Gemini CLI 的回调地址是 `http://localhost:<random-port>/oauth/callback`；服务器接受环回地址上的 `http://` 回调。令牌保存在 `~/.gemini/mcp-oauth-tokens.json`。以上根据厂商页面和服务器代码推导，未做端到端运行。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

除非你在服务器上设置了 `"trust": true`，否则 Gemini CLI 会请你确认工具调用。熟悉这个工具期间，请不要开启 `trust`：DeskUse 的审批默认关闭，Gemini CLI 的确认就是你唯一的一道确认。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Gemini CLI 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。
- Gemini CLI 的请求超时默认为 10 分钟（`"timeout": 600000`，单位为毫秒）。

## 问题排查

### `deskuse` 显示为 Disconnected

1. 如果你在不受信任的文件夹中，运行 `gemini trust`（见上文）。
2. 检查路径里的每个反斜杠是否都写成了两个，路径是否为绝对路径。
3. 自己运行一遍命令，查看它的错误输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。

### 远程服务器连不上

检查条目用的是 `httpUrl` 而不是 `url`：`url` 会选择较旧的 SSE 传输方式，而 DeskUse 不提供这种方式。然后运行 `/mcp auth deskuse` 登录。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Antigravity](./antigravity.md) · [Gemini 应用](./gemini-app.md) · [快速开始](../start/quickstart.md)
