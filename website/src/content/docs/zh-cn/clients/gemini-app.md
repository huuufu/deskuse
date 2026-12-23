---
title: "用 Gemini 控制 Windows 电脑：自定义应用（MCP）设置教程"
description: "用 Gemini 控制电脑：把 DeskUse 添加为 HTTPS 自定义应用。适用人群（美国、18 岁以上、个人账号）、步骤和限制。"
sidebar:
  label: Gemini 应用
  order: 60
---

要让 Gemini 应用控制你的 Windows 电脑，先让 DeskUse 带着公网 HTTPS 地址运行起来，再在 Gemini 网页版中把它的 `/mcp` 地址添加为自定义应用，然后输入你电脑上显示的 6 位配对码。

DeskUse 是一个 MCP 服务器（MCP 是 AI 客户端调用工具所用的协议），它把一台 Windows 电脑的屏幕、鼠标、键盘、Shell 和文件交给 AI 客户端使用。Gemini 应用可以把它作为“自定义应用”来用，但目前只对很小一部分用户开放。

:::note[状态]
- **可信度：据文档和代码推导，未测试。** Google 的文档说明了 Gemini 应用中的自定义 MCP 应用，服务器也实现了这项功能所需的 OAuth 和 MCP 协议。但本项目还没有人记录过与 Gemini 应用的端到端测试。
- **Gemini 一侧的步骤：** 取自 Google 的帮助页面，不是来自实际测试。
- **最后核对：** 2026-12-07。
- **服务器端 OAuth + MCP 验证：** 已于 2026-12-07 在 Windows 11 上完成 RFC 7591 动态客户端注册、PKCE S256、6 位配对码与 Streamable HTTP `/mcp` 端到端实测。
- **厂商文档：** [Connect & manage custom apps for Gemini Apps](https://support.google.com/gemini/answer/17209137?hl=en)。
- DeskUse 是独立的开源项目，与 Google 无关联，非官方项目，也未获 Google 认可。
:::

## 目前谁能用

:::caution[谁能在 Gemini 应用中添加自定义应用]
Google 的帮助页面 [Connect & manage custom apps for Gemini Apps](https://support.google.com/gemini/answer/17209137?hl=en)（核对于 2026-12-07）目前仍写明以下条件：

- 年满 18 岁，并且身在美国；
- 使用个人 Google 账号登录（不支持工作账号和学校账号）；
- 已开启 History（历史记录），关闭时无法使用自定义应用；
- 以英语使用 Gemini。

实际情况中，截至 2026 年 12 月，部分美国以外地区的个人账号在 Gemini 网页端也已陆续可见 **Settings → Connectors → + Custom**（自定义连接器）入口，且无需 Gemini Spark。请以你自己账号的 Gemini 设置菜单是否出现该入口为准。

自定义应用只能在电脑上的 Gemini 网页版中添加。Google 表示，添加后可以在 Gemini 网页版和 Gemini 移动应用中使用。Windows 版 Gemini 桌面应用能否添加或使用自定义应用，目前未核实。

如果你不符合条件，可以改为连接本地客户端，例如 Claude Code、Cursor 或 Codex：见[连接 AI 客户端](./index.md)。
:::

## 你需要准备什么

- 解压到普通文件夹（例如 `C:\Tools\deskuse\`）的 DeskUse，并且 `deskuse-tsfunnel.exe` 与 `deskuse.exe` 放在一起。见[安装](../start/install.md)。
- 你电脑的公网 HTTPS 地址。Gemini 应用是从 Google 的服务器发起连接的，所以 `127.0.0.1` 地址不行。随包附带的方案使用 Tailscale Funnel，需要一个 Tailscale 账号：请先按照[远程访问](../guides/remote-access.md)操作。[Cloudflare Tunnel](../guides/cloudflare-tunnel.md) 是另一种选择。
- Gemini 使用你的电脑期间，电脑要保持开机、未锁屏且已登录。锁屏时截屏会失败。

:::danger[连接之前请先读这一段]
任何完成配对的人都会拿到一个令牌，可以调用服务器的所有操作：屏幕、鼠标、键盘、Shell 和文件。**审批提示默认关闭**，所以高风险操作会无需确认直接执行。如果希望先征求你的同意，请用 `--strict-approvals` 启动服务器（见[开启审批提示](../guides/strict-approvals.md)）。哪些操作无需确认直接执行，列在[安全模型](../concepts/security-model.md)里。
:::

## 开始之前

先检查一次电脑。`doctor` 会输出一份 JSON 报告，不会改动任何东西：

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

对于 Gemini 应用，请看 `tsnet_sidecar_exe`（是否找到了边车程序）、`system_tailscale_running`（`auto` 模式是否会改用已安装的 Tailscale 客户端）和 `winrt_ocr_available`。第一次运行时，Windows 可能会对这个未签名的程序发出警告；见[“Windows 已保护你的电脑”](../help/smartscreen.md)。

## 设置步骤

1. **启动服务器并获得公网地址。** 按照[远程访问](../guides/remote-access.md)操作，直到隧道就绪、你拿到 MCP 地址，例如 `https://<name>.<tailnet>.ts.net/mcp`。

   ![DeskUse 控制台“连接”页面上的两张卡片：MCP 地址及其“复制”按钮，6 位配对码及其剩余有效时间，以及“复制”和“换新码”按钮](../../../../assets/docs/clients/console-connect-zh-CN.webp)

   *示例值：地址和配对码都不是真实的。*

2. **在 Gemini 中打开自定义应用设置。** 在电脑上打开 `gemini.google.com`。点击底部的 **Settings**，再点击 **Connected Apps**。如果看不到 **Connected Apps**，先点击 **Personal Intelligence**。
3. **添加应用。** 在 **Custom apps** 下选择 **Add a custom app**。把 MCP 地址粘贴到 **MCP server URL**。**Advanced features** 留空：服务器支持动态客户端注册（Dynamic Client Registration），所以 Gemini 不需要客户端 ID 或密钥。点击 **Next**。
4. **在授权页面上配对。** Gemini 会在浏览器中打开服务器的授权页面“允许这个客户端控制这台电脑吗？”。在“谁在请求”下，页面显示客户端的名称（标注为“由客户端自行填写，未经验证”）以及浏览器之后要返回的地址。在“你将允许的内容”下，页面列出屏幕、鼠标和键盘、Shell 命令和文件，并提示除非这台电脑运行在严格审批模式下，否则审批提示是关闭的。只有确认这次连接是你自己发起的，才继续：在**配对码**下输入 6 位配对码，然后选择**允许连接**。
   控制台的**连接 AI 客户端**部分会显示配对码和它的剩余有效时间，托盘菜单项**复制配对码**可以复制它。配对码 10 分钟内有效，只能用一次。输错或已过期时，页面会显示“配对码不正确或已过期。请在这台电脑的控制台里查看当前的配对码。”输错五次后，服务器会换一个新的配对码，并显示“配对码连续输错，已被替换成新的。请在这台电脑的控制台里查看新配对码，并在 … 秒后重试。”短时间内尝试次数过多时，会显示“尝试次数过多。请在 … 秒后重试。”
5. **在聊天中使用。** 在 Gemini 聊天中输入 `@`，选择你添加的应用。Google 表示，之后在 Gemini 移动应用中也能使用这个应用。

Gemini 会自己注册为客户端、打开授权页面，并自行用授权结果换取令牌。服务器在这个过程中执行的步骤，见[远程认证](../concepts/remote-auth.md)。

## 安全的第一条提示词

先从只看不动的请求开始：

> 列出我打开的窗口，描述屏幕上有什么。不要点击，也不要输入任何内容。

然后试一个可以撤销的小操作，比如打开记事本并输入一行文字。

## Gemini 会问你什么

Google 表示，Gemini 目前会请你确认写入类操作。服务器默认只提供一个工具 `deskuse`，并用 MCP 注解把它标记为可能改变状态的工具（`readOnlyHint: false`、`destructiveHint: true`）。Gemini 是否根据这些注解决定何时询问，以及是否允许你永久允许这个工具，我们都没有核实。

这个确认发生在 Gemini 内部。服务器看不到它，它也不同于服务器自己的审批提示。在 Gemini 中批准一次这个工具，可能就涵盖了截然不同的操作，从截图到运行 Shell 命令都有，因为它们都是同一个工具的操作。

## 可选：添加技能

发布包里附带 `deskuse-computer-use.zip`，这是一个 Gemini 技能，内含写给模型的说明：如何观测、如何对编号元素执行操作、如何在一次调用中完成多个步骤，以及在你接管时停下。它是可选的，不包含任何代码。见[添加 DeskUse 技能](../guides/gemini-skill.md)。

## 需要了解的事

- **默认只有一个工具。** Gemini 只看到一个工具 `deskuse`。用 `--full-tools` 启动时，会改为列出 41 个工具（`deskuse` 加上 40 个细分工具）。所有客户端拿到的都是同一份列表。
- **审批默认关闭。** 高风险操作会无需确认直接执行。加上 `--strict-approvals` 后，这些操作会在电脑上的对话框或本地控制台中等待你确认，60 秒内没有答复则拒绝。
- **紧急停止。** 按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>（或使用控制台、托盘）让 AI 停下。之后除状态查询外的所有操作都会被拒绝，直到你在屏幕顶部的状态条、控制台或托盘中按下**恢复**。如果这个快捷键被另一个程序占用，它就只在 AI 工作期间以及之后的一分钟内能让 AI 停下。见[保持掌控](../concepts/human-control.md)。
- **Gemini 会收到什么。** 截图和屏幕上元素的文字会通过 Gemini 应用发送给 Google。密码管理器窗口会被涂黑。密码框在完整观测中会被涂黑，在操作后返回的截图中，只要 UI Automation（UI 自动化）及时响应，也会被涂黑（操作刚结束时才出现的登录表单，在那一帧里仍可能未经遮蔽就被发送）；屏幕上其他可见内容都会以图片形式发送。见[哪些数据会离开你的电脑](../concepts/privacy.md)。
- **如果你在同一台电脑的浏览器里和 Gemini 聊天**，在没有指定目标窗口时，服务器会拒绝发往该浏览器标签页的键盘输入，这样 AI 就不会往自己的聊天框里打字。请在提示词里给 AI 指定一个目标窗口（“在记事本中输入……”）。
- **Google 的警告同样适用。** Google 声明，它不控制、不监控也不保障第三方 MCP 服务器的安全，并且自定义应用可能会请求超出需要的数据。它的帮助页面建议只连接你信任的服务器，并移除不再使用的应用。

## 已知限制和待解决的问题

- **令牌有效期。** 配对之后，Gemini 会拿到一个有效期 12 小时的访问令牌和一个有效期 30 天的刷新令牌。每次刷新都会签发一对新令牌，旧的访问令牌立即失效。只要客户端至少每 30 天刷新一次，就会一直保持连接，直到你撤销它。对应的设置是 `config.json` 中的 `auth.access_token_ttl_sec` 和 `auth.refresh_token_ttl_sec`。
- **待解决问题 R1：刷新令牌轮换。** Google 面向 Connected Apps 合作方的 [OAuth 2.1 实现指南](https://developers.google.com/connected-apps/mcp/oauth)（最后更新于 2026-09-14）建议刷新时不要轻易让旧刷新令牌断链。DeskUse 每次刷新都会轮换刷新令牌。2026 年 12 月，每天刷新一周都正常之后，Gemini 应用在一次轮换约 16 分钟后的刷新请求被以 `invalid_grant` 拒绝；日志没有记下它提交的是哪个令牌，最可能是超出原来的 60 秒窗口后又提交了上一个刷新令牌。Gemini 随即断开连接，直到用户重新连接。这次改动之后，DeskUse 会应答这类迟到的重放：只要已签发的新令牌对自己没有被刷新或撤销，就返回它。改动之后的 6 天里，9 次刷新全部被接受，Gemini 一直保持连接；更长时间的记录目前还没有。
- **待解决问题 R2：工具结果中的图片。** 某个第三方项目的 README 称，Gemini 应用只把 MCP 结果中的文本传给模型，丢弃图片块。我们没有核实这一点，Google 的帮助页面也没有说明。如果属实，模型就看不到截图。观测还会返回一份屏幕元素的文本列表（UI Automation 名称，以及 OCR 文本行；服务器只在找到的 UI Automation 元素很少时才会自动加入 OCR 文本行）。每次点击或按键后返回的截图只带元数据，没有元素列表。请报告你看到的情况：见下文。
- **Google 没有说明的内容：** 自定义应用接受哪些传输方式和哪些主机名（`*.ts.net`、`*.trycloudflare.com`）、工具数量上限，以及结果中的图片如何处理。
- **地址必须保持不变。** Cloudflare 快速隧道每次启动都会得到新地址，所以重启后自定义应用就会失效。Tailscale 地址在重启后保持不变。

## Gemini 自带的 Computer Use

Google 在 Mac 版 Gemini 应用中另外推出了一项“Computer use”功能（让 AI 操作电脑）。Google [2026-11-19 的版本说明](https://gemini.google/us/release-notes/?hl=en)称，该功能正以英语向美国年满 18 岁、使用个人账号的 Google AI Plus、Pro 和 Ultra 订阅用户逐步推出。它不是 Windows 功能，与本项目毫无关系。见[内置 Computer Use 与 MCP 服务器对比](../compare/built-in-computer-use.md)。

## 断开或移除应用

- **在 Gemini 中：** 在 **Custom apps** 下关闭该应用，或者打开 **More details**，选择 **Disconnect** 或 **Remove app**。Google 表示，移除应用也会解除 MCP 服务器与你 Google 账号的关联。Gemini 之后是否会在服务器上撤销令牌，未核实。
- **在服务器上：** 停止服务器，删除数据目录中的 `oauth\store.json`。之后所有客户端都必须重新配对。见[远程认证](../concepts/remote-auth.md#revoke-access)。
- **彻底关闭远程访问：** 见[远程访问](../guides/remote-access.md#turn-it-off)。

## 问题排查

检查项和解决办法见 [Gemini 应用连接 MCP 失败](../help/gemini-app-connection.md)，包括配对码过期、被锁定以及连接中途失效等情况。

## 报告你的结果

如果你试过，不论成功与否，都请提交一份[客户端兼容性报告](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml)。写明日期、DeskUse 版本和发生了什么，并事先删掉你的 tailnet 名称、地址、令牌和配对码。

相关页面：[Gemini 技能](../guides/gemini-skill.md) · [远程访问](../guides/remote-access.md) · [安全模型](../concepts/security-model.md)
