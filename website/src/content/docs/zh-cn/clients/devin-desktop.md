---
title: "Devin Desktop（原 Windsurf）MCP 配置与 DeskUse"
description: "DeskUse 与 Devin Desktop（原 Windsurf）：Windsurf MCP 服务器在哪里配置，哪些尚未证实。"
sidebar:
  label: Devin Desktop（Windsurf）
  order: 100
---

Devin Desktop（原 Windsurf）支持本地 stdio MCP 服务器，所以应该能够启动 DeskUse；但它的桌面端文档没有给出配置格式，因此本页暂不提供现成的配置片段。

:::caution[Windsurf 现在叫 Devin Desktop]
Windsurf 的 MCP 文档现在会跳转到 Devin Desktop 的文档。产品名称、菜单和路径还可能再变。动手配置之前，请先查看下面的厂商页面。
:::

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。还没有人用 Devin Desktop 对接 DeskUse 做过端到端测试。
- **配置格式：** 低可信度。厂商的桌面端页面列出了文件名，但没有给出示例。
- **最后核对：** 2026-12-03
- **厂商文档：** [Devin Desktop: MCP](https://docs.devin.ai/desktop/cascade/mcp)
:::

## 厂商文档里写了什么

以下内容来自 Devin Desktop 的 MCP 页面，核对于 2026-12-03：

- 它的本地智能体支持 stdio、Streamable HTTP 和 SSE 三种传输方式，“and OAuth for each”（并且每种都支持 OAuth）。
- MCP 服务器在 Agents 窗口的 **Customize** 页面中、**MCPs** 下添加和管理。顶部的选择器用于设置作用域。**This computer** 视图列出已加载的服务器；**Available** 视图列出来自各个注册表（registry）的服务器。
- 不同作用域对应的配置文件：

  | 作用域 | 文件 |
  | --- | --- |
  | 项目，通过版本控制共享 | `.devin/mcp_config.json` |
  | 项目，仅个人使用（被 git 忽略） | `.devin/mcp_config.local.json` |
  | 用户 | `~/.config/devin/mcp_config.json` |

- 默认情况下，智能体在每次调用 MCP 工具前都会请你批准。
- 保存的 OAuth 凭据过期后，服务器会显示“Needs authentication”；**Authenticate** 会重新走一遍浏览器登录。

## 尚未证实的内容

- **文件格式。** 桌面端页面上的那句“MCP servers are configured in config files on your local machine”（MCP 服务器通过本机上的配置文件配置）链接到了 [Devin CLI 配置页面](https://docs.devin.ai/cli/extensibility/mcp/configuration)。那个页面说明的是一个 `mcpServers` 对象：本地服务器用 `command` 和 `args`，远程服务器用 `url` 加 `transport`。Devin Desktop 是否读取完全相同的格式，页面上没有说明。
- **Windows 上的路径。** 桌面端页面给出的是 `~/.config/devin/mcp_config.json`，CLI 页面给出的 Windows 路径则是 `%APPDATA%\devin\mcp_config.json`。我们不知道 Devin Desktop 在 Windows 上用的是哪一个。
- **登录 DeskUse。** DeskUse 提供动态客户端注册（Dynamic Client Registration），并在授权页面上使用 6 位配对码。Devin Desktop 的 OAuth 流程能否与之配合，未测试。

在有人证实这些之前，`deskuse connect` 不支持 Devin Desktop。如果界面允许输入命令，请通过 **Customize > MCPs** 添加服务器。DeskUse 需要的设置对所有客户端都一样：

| 设置 | 值 |
| --- | --- |
| 命令 | `C:\Tools\deskuse\deskuse.exe`（绝对路径） |
| 参数 | `serve`、`--stdio` |
| 远程地址（如果使用远程访问） | `https://<name>.<tailnet>.ts.net/mcp`，Streamable HTTP |

Windows 上要注意的几条见[到处通用的同一段配置](./index.md#the-same-block-everywhere)，每种连接方式的细节见[其他任意 MCP 客户端](./other-clients.md)。

## 需要了解的事

- 客户端只会看到一个工具 `deskuse`。要改为列出 41 个工具（`deskuse` 加上 40 个细分工具），在参数里的 `--stdio` 后面加上 `--full-tools`。见[工具参考](../reference/tools.md)。
- 审批提示默认关闭：高风险操作，例如点击“删除”按钮、关闭窗口或运行 `Remove-Item`，都会无需确认直接执行。`--strict-approvals` 可以开启审批提示：每次执行高风险操作之前，电脑上会弹出一个 Windows 对话框询问你；60 秒内没有答复，该操作就以 `APPROVAL_TIMEOUT` 失败。见[严格审批模式](../guides/strict-approvals.md)。破坏性操作有一份基于模式匹配的清单，清单里的操作始终会被拒绝；但它不是沙箱。见[安全模型](../concepts/security-model.md)。
- 要立即让 AI 停下，按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。要让它继续，按屏幕顶部状态条里的**恢复**。请读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)。
- 服务器观测到的内容，包括截图，都会发给 Devin Desktop 及其模型提供商。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都按原样发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

## 帮我们确认

如果你在 Windows 上使用 Devin Desktop，一份简短的报告就能让这个页面派上用场：你用的是哪个文件或哪个界面、实际可用的完整 JSON，以及 Devin Desktop 的版本。[报告你的结果](./index.md#report-your-result)。

相关页面：[全部客户端](./index.md) · [Cursor](./cursor.md) · [其他任意 MCP 客户端](./other-clients.md)
