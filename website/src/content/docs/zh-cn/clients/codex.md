---
title: "Codex CLI 与 ChatGPT 桌面应用 MCP 配置：在 Windows 上使用 Computer Use"
description: "Codex MCP 配置：用 codex mcp add 或 config.toml 接入 DeskUse。ChatGPT 桌面应用和 Codex IDE 扩展共用这份配置。"
sidebar:
  label: Codex 和 ChatGPT 桌面应用
  order: 50
---

要让 Codex 通过 MCP 在 Windows 上使用 Computer Use（让 AI 操作电脑），运行 `C:\Tools\deskuse\deskuse.exe connect codex`，然后重新启动 Codex。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Codex CLI 或 ChatGPT 桌面应用对接 DeskUse 做过端到端测试。
- **配置格式：** Codex CLI 为高可信度，ChatGPT 桌面应用为中等可信度，取自厂商文档。示例中的 `.exe` 路径是我们写的；没有哪个厂商页面给出过它。
- **最后核对：** 2026-12-03
- **厂商文档：** [Model Context Protocol (Codex)](https://learn.chatgpt.com/docs/extend/mcp?surface=cli)
:::

据厂商说明，同一台机器上的 ChatGPT 桌面应用、Codex CLI 和 Codex IDE 扩展共用一份 MCP 配置，所以在其中一个里添加的服务器，在其他几个里也会出现。网页版 ChatGPT 不读取这份配置。

## 开始之前

1. 把发布包解压到一个普通文件夹，例如 `C:\Tools\deskuse`。不要解压到数据目录 `%LOCALAPPDATA%\DeskUse`。见[安装](../start/install.md)。
2. 打开终端，运行内置的检查：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不会改动任何东西。`winrt_ocr_available` 应为 `true`，`monitors` 应列出你的屏幕。程序没有做代码签名，所以第一次运行时 Windows 可能会警告你：见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 本地配置（stdio）

运行下面的命令，然后重新启动 Codex：

```powershell
C:\Tools\deskuse\deskuse.exe connect codex
```

它会把[下文](#by-editing-configtoml)给出的表加进 `config.toml`，文件中的其他内容保持不变。之后在 Codex 中输入 `/mcp` 查看已启用的服务器。ChatGPT 桌面应用和 IDE 扩展读取的是同一个文件。这个命令的详细说明见 [`connect`](../reference/cli.md#connect)。

接下来的三节是手动配置的几种方法，选其中一种即可。

### 使用 `codex mcp add`

1. 在终端中运行：

   ```powershell
   codex mcp add deskuse -- C:\Tools\deskuse\deskuse.exe serve --stdio
   ```

   `--` 之后的内容都是 Codex 要运行的命令。

2. 运行 `codex mcp list` 查看这个服务器。要确切检查保存了什么，打开 `config.toml`（见下一节）：`command` 必须是完整路径，`args` 必须是 `["serve", "--stdio"]`。如果不对，按下一节的写法在文件里改正。
3. 启动 Codex，输入 `/mcp` 查看已启用的服务器。

### 直接编辑 `config.toml`

Codex 从 `~/.codex/config.toml`（用户目录下的 `.codex` 文件夹）读取 MCP 服务器。项目也可以有自己的 `.codex/config.toml`，但 Codex 只在受信任的项目中加载它。在 IDE 扩展里，MCP 服务器通过它的齿轮菜单管理。

```toml title="~/.codex/config.toml"
[mcp_servers.deskuse]
command = 'C:\Tools\deskuse\deskuse.exe'
args = ["serve", "--stdio"]
tool_timeout_sec = 120
```

- 路径用的是单引号。在 TOML 里，单引号中的反斜杠按字面处理；如果用双引号，就得把每个反斜杠都写成两个。
- `tool_timeout_sec` 默认为 60 秒。步骤很多的 `batch`、耗时较长的 Shell 命令，或者在你使用电脑时等待的调用，都可能会超过这个时间，所以设成 120 留出一些余量。`startup_timeout_sec` 默认为 10 秒。
- 要开放 41 个工具（`deskuse` 加上 40 个细分工具）而不是一个，使用 `args = ["serve", "--stdio", "--full-tools"]`。

厂商页面没有给出 `config.toml` 在 Windows 上的具体路径。`codex mcp add` 会替你写入正确的文件。

### ChatGPT 桌面应用

1. 打开 **Settings**，选择 **MCP servers**。
2. 选择 **Add server**。
3. 输入名称 `deskuse`，选择 **STDIO**，输入命令 `C:\Tools\deskuse\deskuse.exe serve --stdio`。厂商页面没有说明参数是否要填在单独的字段里；如果有这样的字段，就把 `serve --stdio` 填在那里。
4. 保存，然后选择 **Restart**。

在输入框中输入 `/mcp` 可以查看已连接的服务器。厂商页面没有说明哪些套餐包含这项功能，也没有说明在 Windows 上每一步是否都一样。

## 远程配置（HTTPS + OAuth）

要访问另一台电脑上的 DeskUse 时，用这种方式。在同一台电脑上，请用 stdio。

1. 在那台 Windows 电脑上，以 HTTP 模式启动 DeskUse 并配好公网 HTTPS 地址，然后复制它的 MCP 地址。见[远程访问](../guides/remote-access.md)。
2. 添加地址并登录：

   ```powershell
   codex mcp add deskuse --url https://<name>.<tailnet>.ts.net/mcp
   codex mcp login deskuse
   ```

   把地址换成你自己的 MCP 地址。

   在 ChatGPT 桌面应用中，选择 **Streamable HTTP** 而不是 **STDIO**，输入地址，保存并重启，在提示时选择 **Authenticate**。

3. 浏览器会打开 DeskUse 的授权页面。输入那台 Windows 电脑上的 6 位配对码：控制台的**连接 AI 客户端**部分会显示它，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。

Codex 会自动选择注册方式（`auto`）：服务器支持 Client ID Metadata Documents（客户端 ID 元数据文档）时就用它，否则用动态客户端注册（Dynamic Client Registration）。DeskUse 只提供动态客户端注册，所以 `auto` 预计会选择后者。要强制使用它，运行 `codex mcp login deskuse --oauth-client-registration dcr`。以上根据厂商页面和服务器代码推导，未做端到端运行。

Codex 默认的回调地址是 `http://127.0.0.1/callback`，有时还会带一个与服务器相关的后缀。服务器接受环回回调，但会把它与客户端注册时的地址做精确比较，端口也包括在内。如果登录时出现重定向错误，见[问题排查](#problems)。

在没有浏览器的终端上，使用 `codex mcp login deskuse --no-browser`，并在提示时把完整的重定向地址粘贴回终端。

## 安全的第一条提示词

先从只看不动的请求开始：

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Codex 应该调用 `deskuse` 工具，执行观测或列出窗口的操作。然后试一个你能核对结果的小操作，例如：“打开记事本，输入一行文字。”

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `"--stdio"` 后面加上 `"--full-tools"`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Codex 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

### 这不是 Codex 内置的 Computer Use

Codex 应用有自己的 Computer Use 功能。DeskUse 是一个独立的 MCP 服务器：可以配合多种客户端使用，在同一个工具里还提供 Shell、文件和文档工具，并且可以远程访问。见[内置 Computer Use 与 MCP 服务器对比](../compare/built-in-computer-use.md)。DeskUse 是独立项目，与 OpenAI 没有关联。

## 问题排查

### `codex mcp list` 能看到服务器，但它的工具一直不出现

1. 检查 `config.toml` 里的路径：必须是绝对路径，用单引号括起来，并且指向 `deskuse.exe`。
2. 自己运行一遍命令，查看它的错误输出：`C:\Tools\deskuse\deskuse.exe serve --stdio`（按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束）。
3. 如果服务器在你的电脑上启动得慢，调大 `startup_timeout_sec`。

### 工具调用超时

为 `deskuse` 调大 `tool_timeout_sec`。如果在你碰了鼠标或按下紧急停止之后，每次调用都失败，说明服务器处于暂停状态：按屏幕顶部状态条里的**恢复**。见 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。

### `redirect_uri does not exactly match any registered URI for this client`

浏览器显示的不是授权页面，而是 DeskUse 的“这个连接请求没有被接受”页面，这段文字出现在“服务器返回的信息”下面。如果 Codex 发送的回调地址与它注册时的地址不同，例如只是端口不同，就会出现这条信息。在 `config.toml` 里用 `mcp_oauth_callback_port` 设置一个固定端口（这是 Codex 文档中的设置项；它对本服务器的效果未测试），然后再运行一次 `codex mcp login deskuse`。

### `unknown or unregistered client_id`

浏览器显示的不是授权页面，而是 DeskUse 的“这个连接请求没有被接受”页面，这段文字出现在“服务器返回的信息”下面。Codex 没有注册就尝试登录了。运行 `codex mcp login deskuse --oauth-client-registration dcr`。

## 报告你的结果

试过了吗？无论成功与否，都请[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Claude Code](./claude-code.md) · [Gemini CLI](./gemini-cli.md) · [快速开始](../start/quickstart.md)
