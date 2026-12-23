---
title: "故障排查：MCP 连接失败、截图失败等问题"
description: "DeskUse 常见问题的解决方法：服务器断开、spawn ENOENT、截图失败、输入被阻止、AI 已暂停、隧道等待登录。"
sidebar:
  order: 10
---

DeskUse 的大多数问题，原因不外乎客户端配置里的路径写错、屏幕已锁定、AI 已暂停或已停止，或者隧道还没就绪；请先运行 `deskuse.exe doctor`，再在下面找到对应的报错信息或症状。

每一条的结构都一样：先给解决办法，再说原因，最后指向详细说明。错误码的完整解释见[错误码参考](../reference/error-codes.md)。

## 先运行 `doctor`

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

`doctor` 输出一份 JSON 报告，不会改动任何东西。能回答大多数问题的字段：

| 字段 | 说明 |
| --- | --- |
| `version` | 提交问题报告时要写的版本号。 |
| `config_path`、`policy_path` | 程序读取的是哪个 `config.json` 和 `policy.yaml`。 |
| `autonomous_mode` | `true` 表示 `config.json` 中关闭了审批提示（默认如此）。正在运行的服务器带的 `--strict-approvals` 参数不会显示在这里。 |
| `elevated_admin` | `true` 表示它以管理员身份运行，AI 启动的一切也都以管理员身份运行。 |
| `monitors`、`monitors_count` | 它能看到的屏幕，以及各自的缩放比例。 |
| `winrt_ocr_available` | 你的用户能否使用 Windows OCR。 |
| `tsnet_sidecar_exe`、`system_tailscale_running`、`cloudflared_exe` | 默认模式 `auto` 会选用哪种隧道。 |
| `chrome_cdp_reachable` | 是否有带调试端口的 Chrome 响应。 |

全部字段：[命令行参考](../reference/cli.md#doctor)。

## 安装与启动

### “Windows protected your PC”（Windows 已保护你的电脑）

**解决**：先用 `SHA256SUMS` 校验下载的文件，然后选择**更多信息**（More info）和**仍要运行**（Run anyway），或者解除文件的锁定。**原因**：程序没有代码签名，SmartScreen 不认识它们。**详见**：[“Windows 已保护你的电脑”：运行未签名的程序](./smartscreen.md)。

### 杀毒软件报毒：`deskuse.exe` 或 `deskuse-tsfunnel.exe`

**解决**：用 `SHA256SUMS` 和构建证明（build attestation）校验文件，如果确认文件是原版，就向杀毒软件厂商报告误报；不要关闭杀毒软件。**原因**：这个程序会截屏、向其他程序发送输入、运行 Shell 命令，还可能打开隧道，一些恶意软件也会做这些事。**详见**：[杀毒软件警告](./smartscreen.md#antivirus-warnings)。

### 端口 18765 被占用，服务器启动时退出

**解决**：停止占用该端口的程序，或者用 `serve --port <number>`（或 `config.json` 中的 `server.port`）让 DeskUse 在其他端口启动。**原因**：HTTP 服务器在启动隧道之前默认绑定 `127.0.0.1:18765`，端口被占用时启动会中止，并输出一行 `Error:`。stdio 模式不开放端口，不受影响。**详见**：[命令行参考](../reference/cli.md#serve)。

### `failed parsing config JSON at …` 或 `failed decoding config JSON at …`

**解决**：打开报错信息中提到的 `config.json`，修正其中的 JSON（缺了逗号或引号，或路径里的反斜杠没有写成双反斜杠），然后重新启动。**原因**：每个命令都会先读取 `config.json`；JSON 格式无效时报第一条信息，值的类型不对时（例如该写 `true` 的地方写成了带引号的 `"true"`）报第二条。删除某个键可以恢复它的默认值。**详见**：[配置从哪里来](../reference/config.md#where-configuration-comes-from)。

### 再次启动时只打开控制台就退出

**解决**：这是正常现象；请通过托盘图标使用已经在运行的那一份。**原因**：每个配置文件只能运行一个 HTTP 模式的服务器。再次启动时会输出 `[DeskUse] Already running. Opening the console of the running copy:`（中文界面下为“[DeskUse] 已经在运行。正在打开运行中那一份的控制台:”），后面跟着控制台地址，接着在浏览器中打开这个地址，并以状态码 0 退出（加了 `--silent` 时既不输出也不打开任何东西，直接退出）。用自己的 `--config` 文件启动的副本会单独运行。**详见**：[同一时间只运行一个实例](../guides/autostart-and-tray.md#one-instance-at-a-time)。

### 本地控制台显示锁定界面

**解决**：从托盘图标打开控制台（双击图标，或在它的菜单中选择**打开控制台**）。**原因**：控制台密钥只存在于服务器的内存中，每次启动都会变；托盘打开的是一个一次性链接，会让浏览器标签页完成登录，而上次启动时遗留的标签页或手动输入的地址都没有密钥。没有托盘时，用 `DESKUSE_PRINT_CONSOLE_KEY=1` 启动服务器，再输入启动横幅中打印出的密钥。**详见**：[登录控制台](../guides/autostart-and-tray.md#signing-in-to-the-console)。

## 连接 AI 客户端

### 客户端显示服务器已断开或启动失败

**解决**：在命令行窗口里运行客户端配置中的那条命令（原样照抄），例如 `C:\Tools\deskuse\deskuse.exe serve --stdio`，看它输出了什么，然后修正配置。**原因**：本地客户端会自己启动服务器，所以路径写错、缺少参数或 JSON 文件损坏，都会让它在任何工具调用之前就停下来。如果 DeskUse 支持这个客户端，`deskuse.exe connect` 会显示它启动的是什么，`deskuse.exe connect <name>` 会重新写入正确的条目（[`connect`](../reference/cli.md#connect)）。否则请检查：

1. `command` 是 `deskuse.exe` 本身的绝对路径，而不是它所在文件夹的路径；
2. JSON 中的反斜杠写成了双反斜杠（`C:\\Tools\\deskuse\\deskuse.exe`）；
3. 参数里包含 `serve` 和 `--stdio`；缺了它们，程序会启动 HTTP 服务器和托盘，而不是和你的客户端通信；
4. 程序没有套在 `cmd /c` 里运行。

如果命令能启动，它会输出几行日志然后等待；按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 结束。**详见**：[到处都用同一段配置](../clients/index.md#the-same-block-everywhere)，以及[你的客户端页面](../clients/index.md)中的“问题排查”一节。

### `spawn … ENOENT`

**解决**：把 `command` 指向 `deskuse.exe` 的完整路径，例如 `C:\Tools\deskuse\deskuse.exe`。**原因**：`ENOENT` 的意思是“no such file or directory”（找不到文件或目录）：客户端找不到它要启动的程序。DeskUse 不需要 Python、`uv` 或 Node.js，所以 `spawn uv ENOENT` 或 `spawn uvx ENOENT` 来自另一个基于 Python 的服务器的配置项，而不是这一个。**详见**：[Claude Code：`spawn … ENOENT`](../clients/claude-code.md#spawn--enoent)。

### 客户端里工具调用超时

**解决**：检查 AI 是否已停止或暂停（见[已停止、已暂停或被拒绝](#stopped-paused-or-refused)），电脑上是否有尚未答复的审批询问，以及是否有另一个应用正在使用桌面；如果耗时较长的 Shell 命令需要，再调高客户端自己的超时时间。**原因**：开启 `--strict-approvals` 时，高风险操作最多等 60 秒，等你答复；当另一个使用 DeskUse 的应用正在操作桌面时，使用鼠标、键盘或窗口的操作最多等 45 秒；Shell 命令最多等待其 `timeout_ms`（默认 30 秒）才返回；`wait` 最长可能需要 30 秒；被你用鼠标打断的调用，最多会等 45 秒，等控制权交还；在 stdio 模式下，后面的每个工具调用都要等这样的调用结束（[stdio 模式的限制](../clients/index.md#limits-of-stdio-mode)）；而且每个客户端都有自己的限制。**详见**：[Cursor MCP 超时](../clients/cursor.md#cursor-mcp-timeout-or-failed-tool-call)、[Codex](../clients/codex.md#tool-calls-time-out)、[Claude Code 的限制](../clients/claude-code.md#claude-code-limits-that-matter-here)。

### 客户端只列出一个工具 `deskuse`

**解决**：无需修复；如果想要 41 个工具（`deskuse` 加上 40 个细分工具），用 `--full-tools` 启动服务器。**原因**：默认情况下，服务器只提供一个工具 `deskuse`，用它的 `action` 参数选择具体操作。所有客户端和传输方式看到的列表都一样。**详见**：[一个工具还是 41 个](../reference/tools.md#one-tool-or-41)。

### Gemini 应用无法添加或使用服务器

**解决**：按顺序检查资格、HTTPS 地址、配对码和授权。**原因**：Google 目前只允许年满 18 岁、身在美国、使用个人 Google 账号、开启了 History 且 Gemini 语言为英语的用户使用自定义 MCP 应用；而且 Gemini 应用从 Google 的服务器发起连接，所以需要一个公网 `https://…/mcp` 地址。**详见**：[Gemini 应用无法连接](./gemini-app-connection.md)。

### `401` 和 `invalid_token`，或远程客户端要求重新登录

**解决**：让客户端重新登录，并输入本地控制台中当前的配对码。**原因**：访问令牌缺失、过期（12 小时后）、被吊销或无法识别时，`/mcp` 会返回 `401`，例如删除了 `oauth\store.json` 或换用了另一个数据目录之后。旧的刷新令牌只在为它签发的新令牌对尚未再次刷新或被吊销之前还能用（没有客户端密钥的客户端只有 60 秒）；之后服务器会以 `invalid_grant`（`refresh_token already rotated, or its grace window is over`）拒绝。**详见**：[OAuth 错误](../reference/error-codes.md#oauth-errors)、[远程认证](../concepts/remote-auth.md#token-lifetimes-and-storage)。

## 屏幕与输入

### `Windows gave no picture of the screen (…)`

**解决**：解锁电脑，在你已登录的桌面会话中运行服务器；如果是通过远程桌面连接的，请还原远程桌面客户端的窗口。**原因**：截屏需要一个已解锁、并且 Windows 正在绘制的交互式桌面。屏幕锁定、远程桌面客户端的窗口已最小化或关闭，或者会话没有桌面（例如服务）时，截屏都会失败。这个错误会带着错误码 `INTERNAL` 返回。`status` 操作会在 `desktop` 中说明桌面是否可用，以及不可用的原因。2.1.1 及更早版本的报错则是 `BitBlt/GetDIBits captured 0 scanlines`。**详见**：[它如何看屏幕](../concepts/observation.md#1-capture)。

### `INPUT_BLOCKED: …`

**解决**：把另一个窗口切到最前面，解锁桌面，或者答复 UAC 提示，然后让 AI 重试。**原因**：Windows 没有让鼠标或键盘输入通过。有三种情况：

- `The window in front belongs to '…', which runs with administrator rights, …`：这样的窗口在最前面时，无论输入指向哪里，Windows 都会丢弃没有管理员权限的程序发出的输入。查看仍然可用，[在后台](../guides/work-in-background.md)操作其他窗口也可以。如果 10 秒内没有人使用电脑，指定了其他窗口的操作会自动把那个窗口带到最前面。这个窗口也可能是你看不见的：有些程序会留一个隐藏的窗口在最前面，这时点击任意其他窗口即可。以管理员身份启动 DeskUse 可以解除这个限制，但那样 AI 启动的一切也都会以管理员身份运行。
- `Windows did not take the mouse or keyboard input. …`：桌面已锁定或已断开、正在显示 UAC 提示，或者另一个程序阻止了输入。
- `'…' runs with administrator rights, and Windows lets no program without them use its windows. …`：AI 想在后台操作这类程序的窗口。这一步请你自己来做。

**详见**：[`INPUT_BLOCKED`](../reference/error-codes.md#input_blocked)。

### 找到的元素很少或一个都没有，或者文字识别不出来

**解决**：把你要操作的应用切到最前面或者说出它的名字，再观测一次；如果应用显示的控件很少，让 AI 用 `include_ocr: true` 观测；要识别其他语言的文字，请为你的 Windows 用户安装那种语言。**原因**：

- 一次观测只读取前台窗口或目标窗口，最多 120 个元素，限时 2.5 秒。后面的窗口和任务栏不会读取。在很大的窗口中，用 `find` 加上控件的名称能查找得更远。
- 游戏、基于画布（canvas）的应用以及一些自绘界面的应用暴露的控件很少。这时 OCR 会补充文本行，但它们只是文字的位置，不是控件。
- AI 不传 `include_ocr` 时，只有 UI Automation 找到的有名称或值的元素少于 8 个（标题栏、菜单和滚动条不计算在内），OCR 才会自动运行。`include_ocr: false` 会关闭 OCR。
- OCR 只识别你的 Windows 用户已安装的语言。`doctor` 会报告 `winrt_ocr_available`。

**详见**：[UI Automation 树](../concepts/observation.md#3-the-ui-automation-tree)、[离线 OCR](../concepts/observation.md#4-offline-ocr)。

### 带 `target_window` 的 `observe` 返回了整个屏幕

**解决**：让 AI 用窗口的 `hwnd`（从 `list_windows` 获得）来观测，或者用 `window_control` 的 `lock_target` 锁定该窗口。**原因**：这是文档中写明的行为，不是故障：`target_window` 只会把窗口切到最前面，截取的仍然是整个显示器。加上 `background: true` 时，则只截取这个窗口。**详见**：[截屏](../concepts/observation.md#1-capture)、[`desktop_observe`](../reference/tools.md#desktop_observe)。

### `ELEMENT_NOT_FOUND`、`STALE_ELEMENT` 或 `STALE_OBSERVATION_ID`

**解决**：模型应当重新观测，或者用 `find` 说出控件的名称；你不需要做任何事。**原因**：窗口中没有任何东西叫 `find` 所要的名称（`ELEMENT_NOT_FOUND: Nothing in window '…' (…) says '…'.`）；或者这个名称属于某个未打开的菜单中的一项（错误信息会说明，模型应当改用 `menu`）；或者元素编号已经失效。编号只属于一次观测。以下情况下，服务器会拒绝 `element_id`：编号不在该次观测中（`ELEMENT_NOT_FOUND: SoM element_id=<n> not found in latest observation.`）；来自已超过 60 秒的观测，或者控件已经消失、已被完全盖住（`STALE_ELEMENT`，通常以 `call observe again.` 结尾）；或者来自服务器已不再保留的观测（它只保留最近 24 次）。如果 UI Automation 无法说明哪个控件拥有键盘焦点（没有及时响应、返回了错误，或者读不出该控件是不是密码框），不带目标的 `type` 调用会以 `STALE_ELEMENT` 结束（`Could not check which control has the keyboard focus before typing (…); refusing to type into an unverified control.`）。模型应当用元素编号或位置来指定输入框；如果在某个应用里反复出现，你自己先点进输入框一次就行。**详见**：[`STALE_ELEMENT`](../reference/error-codes.md#stale_element)、[`ELEMENT_NOT_FOUND`](../reference/error-codes.md#element_not_found)、[`STALE_OBSERVATION_ID`](../reference/error-codes.md#stale_observation_id)。

### `FOCUS_FAILED`

**解决**：还原目标窗口或点击它一次，关闭抢占焦点的对话框，再让 AI 用准确的 `target_window` 或 `hwnd` 重试。**原因**：服务器只有在确认正确的窗口位于最前面时才会发送输入。常见的信息：

- `No visible window matched target_window='<text>'. Call list_windows to inspect available windows.`
- `Failed to bring target window '…' (…, hwnd=…) to foreground; refusing to send blind input.`
- `Refusing keyboard input into AI host browser '…' (…) without explicit target_window or hwnd.` 位于最前面的浏览器窗口显示的是 AI 聊天界面（标题中含有 Gemini、Google AI Studio、Claude 或 ChatGPT），所以除非 AI 指定了目标，否则服务器不会向它输入。请在提示词里写明目标，例如“在记事本里输入……”。

**详见**：[`FOCUS_FAILED`](../reference/error-codes.md#focus_failed)。

### `AMBIGUOUS: Multiple windows matched target_window=…`

**解决**：模型应当用信息中列出的正确候选窗口的 `hwnd` 重试，或者使用更长的一段标题。**原因**：`target_window` 匹配到了不止一个可见窗口；信息中最多列出六个候选。**详见**：[`AMBIGUOUS`](../reference/error-codes.md#ambiguous)。

### `AMBIGUOUS: … controls fit '…' in window '…'`

**解决**：模型应当说明是哪一个：用 `nth`、`near`（旁边的一段文字）、`role`，或者写出更完整的名称。**原因**：有几个控件与 `find` 中的名称同样匹配，例如每一行都有一个“Delete”按钮。没有点击任何东西。返回结果的第二部分列出了这些控件和它们的序号。**详见**：[用名称指定控件](../concepts/observation.md#naming-a-control-instead)、[`AMBIGUOUS`](../reference/error-codes.md#ambiguous)。

### `TIMEOUT: Waited … s: …`

**解决**：模型应当查看屏幕上现在是什么；只有程序仍在工作时，才等得更久一些（`timeout_ms`，最多 30 秒）。**原因**：`wait` 结束时，没有等到它要等的东西。在 2.1.1 及更早版本中，这样的调用算作成功，并带有 `matched: false`；现在它是一个错误，这样批量步骤就会停在那里。如果信息后面接着 `The program did not answer, or its text could not be read.`，说明 DeskUse 无法判断要等的事是否已经发生。如果信息说浏览器被其他窗口完全遮住了，请让它露出窄窄一条。视频永远不会稳定下来，所以 `until: "rest"` 在那里等不到结果。

`TIMEOUT: Another AI app has been using this desktop for 45 s, so nothing was done. …` 是另一种情况：有多个应用在使用 DeskUse，而同一时间只有一个能使用鼠标和键盘。请等另一个应用完成，或者停止它的任务。如果另一个应用在等你审批，请先答复那个询问。**详见**：[`TIMEOUT`](../reference/error-codes.md#timeout)。

### `NOT_SUPPORTED: … cannot be done in the background, so nothing was done. …`

**解决**：你不需要做任何事；模型应当用 `background: false` 重新调用，这会把窗口切到前台。如果你不想让出前台，请自己完成这一步。**原因**：AI 正在你窗口后面的窗口里工作，而它想做的事只有真实输入才能完成，例如拖拽或右键点击。如果是由 Windows 绘制的菜单，错误信息是 `This menu opens only in the window in front, …`；模型应当用 `menu` 指定菜单项，这种方式在后台也有效。**详见**：[哪些事做不到](../guides/work-in-background.md#what-it-cannot-do)、[`NOT_SUPPORTED`](../reference/error-codes.md#not_supported)。

### 浏览器的画面是旧的

**解决**：移动你的窗口，让浏览器露出窄窄一条，或者让 AI 把它切到最前面。**原因**：浏览器以及基于浏览器的应用被其他窗口完全遮住时会停止绘制。这时 AI 在后台得到的是最后一次绘制的画面；返回结果中的 `note` 会说明这一点。对于 Chrome，[Chrome 扩展](../guides/chrome-extension.md)没有这个限制。**详见**：[限制](../guides/work-in-background.md#limits)。

### AI 看得见某个程序，却点击不了

**解决**：让 AI 说出按钮上的文字，或者使用截图中的位置。**原因**：有些程序的界面全部由自己绘制，不向 UI Automation 提供任何信息。它们的文字由 OCR 找到，点击时就点在文字所在的地方；没有文字的图标只能按位置点击。**详见**：[离线 OCR](../concepts/observation.md#4-offline-ocr)、[已知限制](./known-limitations.md#works-only-under-conditions)。

### 截图的一部分被黑色区域盖住

**解决**：关闭或最小化密码管理器，或者把它从 AI 正在操作的窗口处移开。**原因**：敏感窗口在能看见的地方会被涂黑。位于终端、透明窗口或刚打开的窗口后面的敏感窗口也会被涂黑，因为它可能会透出来。**详见**：[敏感窗口](../concepts/observation.md#2-sensitive-windows)。

## 已停止、已暂停或被拒绝

### `USER_CONTROL: Physical mouse or keyboard input detected …`

**解决**：按屏幕顶部状态条里的**恢复**，或者在本地控制台或托盘菜单中恢复；也可以 10 秒不碰鼠标和键盘。**原因**：AI 正在点击或输入时你使用了鼠标或键盘，于是它让出了控制权。无输入 10 秒后，控制权会自动交还，但以下情况除外：你在短时间内打断了两次，`control_guard.resume_after_idle_sec` 为 `0`，或者状态条已关闭。如果信息中有 `the person is typing or moving the mouse`，或者说你正在为另一个 AI 应用做某件事，说明操作到达时你正在使用电脑；没有任何东西被暂停，AI 直接重试即可。**详见**：[人工让位](../concepts/human-control.md#human-yield)、[`USER_CONTROL`](../reference/error-codes.md#user_control)。

### `CONTROL_RETURNED: The person used the PC …`

**解决**：无需处理；模型应当重新查看屏幕，然后继续。**原因**：你打断了一个操作，之后停了下来，所以控制权已经交还给 AI。这个操作没有执行，或者没有执行完。**详见**：[`CONTROL_RETURNED`](../reference/error-codes.md#control_returned)。

### `LOOK_ONLY: The person lets the AI look, but not change anything …`

**解决**：如果要让 AI 操作，请在托盘菜单或控制台的**设置**视图中关闭**只看不动**。如果没有托盘图标，请在 `config.json` 中把 `control_guard.look_only` 设为 `false`，然后重启服务器。**原因**：开启这项设置后，AI 可以看到屏幕，读取文件、文档和网页，但所有会做出改动的操作都会被拒绝：鼠标、键盘、窗口、程序、命令、文件、剪贴板和浏览器。开启时，它对桌面上的每个 DeskUse 都生效。关闭时，只对从同一个 `deskuse.exe` 文件运行的服务器有效；如果某个应用仍然收到这个错误，请重启该应用。**详见**：[只看不动](../concepts/human-control.md#look-only)、[`LOOK_ONLY`](../reference/error-codes.md#look_only)。

### AI 没有察觉我在用鼠标

**解决**：如果你通过远程控制软件或辅助输入工具使用这台电脑，在控制台的**设置**视图中开启**远程输入也算我的**，它立即生效。如果没有控制台，请在 `config.json` 中把 `control_guard.count_remote_input` 设为 `true`，然后重启服务器。**原因**：默认情况下，其他程序发送的输入不算你的输入。AI 只是在查看、运行 Shell 命令或在后台工作时（这时状态条上的文字以“后台”开头），你的输入同样不起作用；<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 可以连这些一起停下。使用 `--no-guards` 时，没有任何机制会察觉到你。**详见**：[远程控制软件](../concepts/human-control.md#remote-control-software-and-input-aids)。

### 看不到指针、发光的边缘或状态条

**解决**：检查控制台**设置**视图中的**桌面上的显示**，或者 `config.json` 中 `control_guard.overlay` 下的键和 `enable_amber_border`，并确认服务器不是用 `--no-guards` 启动的。**原因**：只有 AI 操作桌面期间以及之后的 12 秒内，才会画出浮层。它不显示 Shell、文件或 `browser_*` 操作；在来宾模式下，也不显示来宾系统里发生的事。AI 在后台工作时，只显示状态条。录屏或共享的屏幕中没有它，这是有意为之，除非开启了 `control_guard.overlay.show_in_recordings`。**详见**：[实时浮层](../concepts/human-control.md#the-live-overlay)。

### `EMERGENCY_STOPPED: Global kill switch is active. Reset emergency stop before resuming.`

**解决**：想让 AI 继续时，按状态条里或本地控制台中的**恢复**，或者在托盘菜单中选择**恢复 AI 控制**。只需按其中一个，一起被停止的每个应用就都会继续。状态条 30 秒后会消失；AI 再次尝试做什么时，它又会出现。如果关闭了状态条，又没有托盘图标，请启动 `deskuse.exe serve --tunnel none`，并在它的托盘菜单中选择**恢复 AI 控制**；只要还有另一个已停止的 DeskUse 在运行，只重启客户端是不够的。**原因**：有人按了 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 或 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>，或者点了控制台中的**停止**或托盘中的**紧急停止**，这些会停下桌面上的每个 DeskUse；也可能是点了状态条里的**停止**，它只停下这一个。在这样的停止期间启动的服务器也会处于停止状态。除 `desktop_status`（即 `status` 操作）以外的所有工具都会被拒绝，AI 的 Shell 会话也已被结束。没有用于恢复的快捷键。**详见**：[紧急停止](../concepts/human-control.md#emergency-stop)。

### `HUMAN_TAKEOVER: User manually took over desktop control.`

**解决**：完成手动步骤，然后按状态条里或本地控制台中的**恢复**，或者在托盘菜单中选择**恢复 AI 控制**。**原因**：你在控制台中选择了**暂停**，或在托盘中选择了**暂停 AI**，或者 AI 通过 `request_human` 把控制权交给了你（为了输入密码、验证码或付款）。**详见**：[人工接管](../concepts/human-control.md#human-takeover)。

### 按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 没有反应

**解决**：使用控制台中的**停止**或托盘中的**紧急停止**，或者在 AI 点击或输入时动一下鼠标，再按随即出现的状态条里的**停止**；然后找出是哪个程序占用了这个快捷键，关闭它，或者给它换一个快捷键。DeskUse 每 5 秒重新向 Windows 申请一次快捷键，所以不需要重启。**原因**：Windows 只把一个快捷键分配给一个程序。多份 DeskUse 共用它：由其中一份持有，并转达停止。如果它被其他类型的程序占用，或者被 2.1.1 及更早版本的 DeskUse 占用，这个组合键就只在 AI 工作期间（直到正在运行的命令结束）以及最后一次操作之后的一分钟内能让 AI 停下（设置了 `control_guard.enable_human_yield: false` 时则完全无效）。这时控制台会显示“另一个程序占用了 Ctrl+Alt+F12，在这里它只在 AI 工作时能停止 AI。”，启动横幅的 `Emergency Stop` 一行也会说明这一点。设置 `control_guard.enable_global_hotkey: false` 会关闭快捷键；用 `--no-guards` 启动的服务器则不会被任何快捷键停下。**详见**：[紧急停止的限制](../concepts/human-control.md#emergency-stop)、[stdio 模式的限制](../clients/index.md#limits-of-stdio-mode)。

### `APPROVAL_TIMEOUT: User approval timed out after 60s (fail-closed).`

**解决**：在 60 秒内回应 Windows 对话框或控制台卡片；如果通过 stdio 启动 DeskUse 的客户端从不显示对话框，请从它的参数中去掉 `--no-native-dialog`。**原因**：开启严格审批模式后，高风险操作会等人确认，超过 `default_approval_timeout_sec`（60 秒）就被拒绝。通过 stdio 启动的服务器没有控制台，所以加上 `--no-native-dialog` 时，每个这样的操作都会以超时告终。**详见**：[严格审批模式](../guides/strict-approvals.md#how-you-answer)、[`APPROVAL_TIMEOUT`](../reference/error-codes.md#approval_timeout)。

### 开了严格审批模式，却什么都没问

**解决**：检查服务器是怎么启动的，以及执行的是什么操作。**原因**：

- `.vbs` 和 `.bat` 启动器以及开机自启动都不会传 `--strict-approvals`；请改为在 `config.json` 中设置 `"autonomous_mode": false` 并重启。
- `doctor` 显示的是 `config.json` 中的值，而不是传给正在运行的服务器的参数。
- 只有高风险（L3）操作才会询问。文件写入、Excel 和 Word 写入工具，以及不匹配任何风险模式的 Shell 命令，都从不询问，除非它们会改变 AI 客户端启动的程序。
- 如果你在控制台中选择了 **10 分钟内允许同类操作**，那么在这个临时许可到期之前，或者在紧急停止、暂停或控制台**审批**视图中的**重新询问**结束它之前，同类操作都会直接执行，不再提示。

**详见**：[哪些操作仍然无需确认直接执行](../guides/strict-approvals.md#what-still-runs-without-asking)。

### `POLICY_DENIED: …`

**解决**：读一下冒号后面的原因；如果操作是正当的，而且该规则不是内置规则，就修改 `policy.yaml` 或 `config.json`。**原因**：该操作命中了始终拒绝的规则或固定的防护，没有执行。有三条信息可以通过修改配置解决：

- `Exceeded action rate limit (300 actions/min).`：一分钟内需要策略检查的操作超过了 `max_actions_per_minute`。等一会儿，或者在 `policy.yaml` 中修改这个上限。
- `tool group '<group>' is disabled in config.json`：把对应的 `system_tools.enable_*` 键设为 `true`，然后重启。
- `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (…)`：`switch_mode` 切换到 `sandbox` 或 `hyperv` 需要一个由你自己搭建的 Guest Agent（来宾代理）。把 `isolation.guest_agent_host` 设为运行它的虚拟机的地址（或者把 `isolation.default_mode` 设为来宾模式），然后重启；见[在虚拟机中运行](../guides/run-in-a-vm.md#option-3-gui-actions-only-through-the-guest-agent)。

**详见**：[`POLICY_DENIED`](../reference/error-codes.md#policy_denied)、[自定义策略](../guides/customize-policy.md)。

### 修改 `policy.yaml` 或 `config.json` 后不生效

**解决**：修改 `config.json` 后要重启服务器，或者在控制台中更改设置，控制台会注明是否需要重启；对于 `policy.yaml`，检查文件是否是有效的 YAML，以及你改的是否是 `doctor` 中 `policy_path` 指向的那个文件。**原因**：服务器不监视 `config.json` 的变化，只在启动时读取它。`policy.yaml` 在修改时间变化时会重新加载，但解析失败的文件会被忽略且不报错，之前的策略继续生效；只有重启时才会报告，信息为 `failed parsing policy YAML at …`。无效的正则表达式会被跳过，并在日志中留下一条警告。某些列表中的内置条目每次加载时都会重新加回去，所以删除它们没有效果。**详见**：[修改如何生效](../guides/customize-policy.md#how-changes-are-picked-up)、[哪些内容无法删除](../guides/customize-policy.md#what-you-cannot-remove)。

## 隧道与远程访问

下面各标题中的阶段名，是启动横幅中 `Tunnel Status` 一行以及状态 API 里的值。控制台用文字显示同样的状态：在这三个阶段，**连接**视图分别显示“设置：第 1 步，共 3 步”“设置：第 2 步，共 3 步”或“设置：第 3 步，共 3 步”；**设置**和**诊断**视图中的**公网地址**则显示类似“Tailscale Funnel（随附的边车程序） · 等待登录”的内容。

### 隧道一直在等待登录 Tailscale（`needs_login`）

**解决**：在控制台的“设置公网地址”下选择**登录 Tailscale**，或者打开启动横幅中 `Action Link` 那一行的链接，登录 Tailscale。**原因**：随包附带的边车程序是一个新的 Tailscale 节点，需要用你的 Tailscale 账号登录一次。加了 `--silent` 或 `--no-auto-open-login` 时，不会自动为你打开浏览器。已安装但没有运行的 Tailscale 客户端也会报告需要登录。**详见**：[用随包附带的边车程序设置](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar)。

### 隧道一直在等待开启 Funnel（`needs_funnel_enable`）

**解决**：在控制台中选择**打开 Tailscale 页面**（或者打开命令行窗口中 `[DeskUse] Enable Funnel for your tailnet (needed once):` 这一行后面输出的链接；中文界面下这一行为“[DeskUse] 请为你的 tailnet 启用 Funnel（只需一次）:”），为你的 tailnet 批准 Funnel；你需要是该 tailnet 的 Owner、Admin 或 Network admin 才能修改它的策略。**原因**：节点要发布地址，Tailscale 要求先开启 MagicDNS、HTTPS 证书和 `funnel` 属性。服务器每隔几秒检查一次，直到 Funnel 可用。**详见**：[远程访问，第 4 步](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar)。

### 隧道停在 `issuing_cert`

**解决**：耐心等待，保持服务器运行，等它报告就绪后再从另一台设备检查这个地址；Tailscale 提到，新的公网 DNS 记录最多可能需要 10 分钟才能生效。**原因**：边车程序会先申请 HTTPS 证书，再报告地址已就绪；申请失败时会以逐渐拉长的间隔重试。如果一直失败，控制台会显示边车程序传来的错误；报告问题时请附上它。**详见**：[远程访问](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar)。

### 启动服务器后，本机已安装的 Tailscale 客户端被开启了 Funnel

**解决**：如果你不需要公网地址，用 `--tunnel none` 启动；如果想改用随包附带的边车程序，用 `--tunnel tsnet`；要让选择永久生效，运行 `deskuse.exe config --tunnel-mode <mode>`。**原因**：在默认模式 `auto` 下，正在运行的 Tailscale 客户端优先于边车程序，服务器会在它上面运行 `tailscale funnel --bg http://127.0.0.1:18765`，替换掉 443 端口上已有的任何 Funnel。正常退出时，服务器会再把这个 Funnel 关掉。**详见**：[`auto` 如何选择隧道](../guides/remote-access.md#how-auto-chooses-a-tunnel)、[关闭它](../guides/remote-access.md#turn-it-off)。

### 重启后公网 URL 变了

**解决**：使用稳定的地址（Tailscale 或 Cloudflare 命名隧道），并用新 URL 在远程客户端中重新添加服务器。**原因**：Cloudflare 快速隧道（`--tunnel quick`，或 `auto` 的最后一个后备选项）每次启动都会得到一个新的 `*.trycloudflare.com` 地址。**详见**：[Cloudflare 快速隧道](../guides/cloudflare-tunnel.md#quick-tunnel)。

## Chrome、文件与文档

### `Chrome CDP unreachable at … (launch Chrome with --remote-debugging-port=9222)`

**解决**：自己用 `--remote-debugging-port=9222` 和一个单独的 `--user-data-dir` 启动 Chrome，然后确认 `doctor` 显示 `chrome_cdp_reachable: true`。**原因**：三个 Chrome 操作需要在 `system_tools.chrome_cdp_url` 有一个带调试端口的 Chrome，而服务器从不会以这种方式启动 Chrome。从 Chrome 136 起，使用默认配置文件夹时，这个端口会被忽略。**详见**：[用调试端口启动 Chrome](../guides/chrome-cdp.md#start-chrome-with-a-debugging-port)。

### `no open Chrome page tabs found`

**解决**：在带调试端口运行的那个 Chrome 中打开一个普通标签页。**原因**：Chrome 操作针对的是网页标签页，显示服务器自身控制台或授权页面的标签页对它们是隐藏的。**详见**：[Chrome 故障排查](../guides/chrome-cdp.md#troubleshooting)。

### `INVALID_PARAMS: '…' is … bytes; this reader accepts files of at most … bytes`

**解决**：把文件拆分，或者导出成更小的文件（例如把一个工作表另存为 CSV）；也可以在文件自己的应用程序里打开它，让 AI 用屏幕操作来处理。**原因**：文档读取功能在解析之前，就会拒绝超过 64 MiB 的 Word 或电子表格文件，以及超过 256 MiB 的 PDF；其他信息会写明触发的是哪一项限制，例如 zip 条目数、解压后的大小，或者在工作表已用区域超过 5,000,000 个单元格时出现的 `sheet '<name>' spans <n> cells …`。**详见**：[Excel、Word、PDF 和 CSV 的限制](../guides/office-documents.md#limits)。

## 还是没解决？

收集 `doctor` 的输出、版本号（`deskuse.exe --version`）、你用的客户端和确切的报错信息，删掉其中的令牌、配对码和你的公网 URL，然后按照[获取帮助与反馈问题](./support.md)操作。请先查看[已知限制](./known-limitations.md)：有些行为是已记录的不足，不是故障。

相关：[常见问题](./faq.md) · [错误码](../reference/error-codes.md) · [快速开始](../start/quickstart.md) · [帮助概览](./index.md)
