---
title: "DeskUse 工作原理"
description: "一次工具调用的完整路径：传输方式、安全检查、基于 UI Automation、Set-of-Mark 和 OCR 的观测、带回退的输入，以及返回结果。"
sidebar:
  order: 20
---

DeskUse 是一款 Windows MCP 服务器（MCP 是 AI 客户端调用工具所用的协议）：AI 客户端通过 stdio 或 HTTPS 发来工具调用，服务器让它依次通过一组固定的安全检查，然后观测屏幕，或者借助 UI Automation、真实输入、Shell、文件或 Chrome 执行操作，再把结果发回；下一步做什么，由 AI 客户端里的模型决定。

服务器本身不做任何规划或决策。它只在被要求时观测和执行，并拒绝检查和策略不允许的操作。本页沿着代码跟踪一次调用，方便你找到每个部分，并判断它能保护什么。

:::caution[审批默认关闭]
默认情况下，服务器会不经询问直接执行高风险操作（`autonomous_mode` 为 `true`）。只有“始终拒绝”清单中的操作会被拒绝。启动时加上 `--strict-approvals`，才会先询问你。参见[安全模型](./security-model.md)。
:::

## 循环

1. **观测。** AI 调用 `observe`。服务器返回一张带编号标记的截图和一份元素列表（[截图与屏幕识别](./observation.md)）。模型知道控件上写着什么时，会跳过这一步。
2. **决策。** AI 客户端里的模型选出一个操作，例如“点击元素 7”或“点击保存”。这一步发生在 DeskUse 之外。
3. **执行。** AI 调用 `click`、`type`、`hotkey` 等，或者 Shell、文件、文档、浏览器操作。服务器先检查，再执行，等画面稳定下来，然后附上一张新截图。
4. **检查。** 模型查看新截图后继续，或者再观测一次。

一次调用可以包含多个操作（`batch`，最多 50 步）。两步之间，会给屏幕留出反应的时间；某一步指定的目标如果还没有出现，会等它出现。以后还要用到的步骤，可以保存为[配方](../guides/recipes.md)。

默认情况下，AI 客户端只看到一个统一工具 `deskuse`，并在参数中传入操作名（`action: "observe"`）。加上 `--full-tools` 后，服务器会列出 41 个工具：`deskuse` 加上 40 个独立工具。两种方式运行的是同一套代码。参见[工具参考](../reference/tools.md)。

## 架构

![一次工具调用的示意图：AI 客户端通过 stdio，或者经由可选的隧道、通过带 OAuth 的 HTTPS，连接到你电脑上的 MCP 服务器；调用要先通过各项检查（停止状态、你最近的输入、窗口焦点、元素是否仍然有效）和策略（始终拒绝、询问、直接执行）；被允许的调用会交给桌面（观测：截图、UI Automation、OCR、编号标记；执行：先用 UI Automation，再用窗口消息，最后用鼠标和键盘），或者交给 Shell、文件、文档和 Chrome；结果和一张截图返回给客户端。属于你的那一行包括紧急停止 Ctrl+Alt+F12、用于配对、审批和恢复的控制台与托盘，以及由你的鼠标或键盘输入引起的暂停。](../../../../assets/docs/concepts/how-it-works.png)

*示意图，不是截图。图中有所简化：你自己的鼠标或键盘输入只在 AI 发送输入期间才会让 AI 暂停（你刚刚输入之后，下一个输入操作会等到你停下满 1.5 秒；在后台工作时，这两点都不适用），而且“询问”只有在加上 `--strict-approvals` 时才会变成提示，正如图中的虚线所示。*

### 传输方式

两种传输方式共用同一个 JSON-RPC 分发器和同一个工具注册表，它们在启动时根据 `config.json` 构建一次。客户端类型不会影响列出哪些工具。

| | stdio | Streamable HTTP |
| --- | --- | --- |
| 由谁启动 | AI 客户端，执行 `deskuse.exe serve --stdio` | 你（双击、启动器、开机自启动或 `serve`） |
| 传输格式 | stdin 和 stdout 上每行一条 JSON-RPC 消息或一个批量请求；日志输出到 stderr | 默认在 `127.0.0.1:18765` 上 `POST /mcp`；JSON 响应；`GET /mcp` 返回 405（没有服务器发起的流） |
| 认证 | 无（进程是客户端自己启动的） | Bearer 令牌：OAuth 访问令牌；在直接的环回连接上也可以用本地 Bearer 令牌 |
| 公网地址 | 无 | 可选隧道：随包附带的 `deskuse-tsfunnel.exe` 边车程序（Tailscale Funnel）、已安装的 Tailscale 客户端，或 `cloudflared` |
| 控制台、托盘、配对码 | 无 | 有 |
| 加上 `--strict-approvals` 时的审批提示 | Windows 对话框 | Windows 对话框和控制台中的卡片 |
| 同时发来多个调用 | 工具调用逐个执行；其他请求在此期间照常应答 | 调用并行执行；桌面操作之间互相等待 |
| 同时运行多个服务器 | 可以，每个启动它的应用各有一个 | 每个 `config.json` 一个 |
| 紧急停止快捷键、因你的输入而暂停、实时浮层 | 有，除非加了 `--no-guards` | 有，除非加了 `--no-guards` |
| 代码 | `crates/winuse-mcp/src/stdio.rs` | `crates/winuse-mcp/src/http_server.rs`、`tunnel.rs`；OAuth 在 `crates/winuse-security/src/oauth.rs` |

支持的 MCP 协议版本为 `2024-11-05`、`2025-03-26` 和 `2025-06-18`。服务器只提供工具：资源列表和提示词列表都是空的。远程访问、OAuth 和配对码的说明见[远程认证](./remote-auth.md)和[远程访问](../guides/remote-access.md)。HTTP 路由列在 [HTTP 参考](../reference/http-api.md)中。

## 执行操作前的检查

`click` 这样的图形界面写操作会按以下顺序通过这些检查。第一项未通过的检查会以错误码终止这次调用，不会有任何点击或输入。

| # | 检查 | 失败时的错误 | 代码位置 |
| --- | --- | --- | --- |
| 0 | 同一时间只运行一个桌面操作。使用鼠标、键盘、窗口或剪贴板的操作还要等待其他应用的 DeskUse 服务器，最多 45 秒（[一次一个](./human-control.md#in-stdio-mode-and-with-several-ai-apps)）；在后台工作时，只有打开程序、窗口控制和剪贴板需要等待。 | `TIMEOUT` | `ToolRegistry::desktop`，`crates/winuse-mcp/src/tools.rs`；`take_turn`，`crates/winuse-win32/src/neighbours.rs` |
| 1 | AI 可以做出改动，而不是只能查看。 | `LOOK_ONLY` | `only_reads`，`tools.rs`；`RuntimeState::ensure_may_touch`，`crates/winuse-common/src/state.rs` |
| 2 | 引擎没有处于停止或接管状态。如果是会自行结束的暂停，就等它结束，最多 45 秒。 | `EMERGENCY_STOPPED`、`HUMAN_TAKEOVER`、`USER_CONTROL`、`CONTROL_RETURNED` | `RuntimeState::ensure_can_act`，`state.rs`；`ToolRegistry::call`，`tools.rs` |
| 3 | 你已有 1.5 秒没有使用鼠标或键盘。不足的时间会等待补足，最多约 4 秒。这适用于 `click`、`move`、`type`、`hotkey`、`scroll` 和 `drag`，以及所有会把窗口切到前台的操作，但不适用于后台操作。 | `USER_CONTROL` | `wait_for_the_person`，`tools/desktop.rs` |
| 4 | `observation_id` 和 `element_id` 存在，而且足够新。 | `STALE_OBSERVATION_ID`、`ELEMENT_NOT_FOUND` | `aim`，`tools/aim.rs` |
| 5 | `target_window` 恰好匹配一个窗口（如果上一个操作还在打开它，会等它出现），该窗口会被切到前台并经过确认；使用 `background` 时则留在原处。未指定目标时，拒绝向 AI 聊天所在的浏览器标签页发送键盘输入。 | `AMBIGUOUS`、`FOCUS_FAILED`、`WINDOW_NOT_FOUND` | `ensure_target_window_foreground`，`tools/desktop.rs`；`is_ai_host_browser_window`，`crates/winuse-win32/src/dpi.rs` |
| 6 | 用 `find` 指定的控件存在，而且恰好有一个最匹配。如果上一个操作可能还会让它出现，或者它仍是灰色，会一直等到该操作之后 2.5 秒。 | `ELEMENT_NOT_FOUND`、`AMBIGUOUS` | `find_one`，`tools/find.rs` |
| 7 | 目标点位于真实的显示器上，没有被其他窗口遮挡，而且该位置的实时元素仍与编号元素一致。已移动的控件会重新查找，被部分遮挡的控件会在露出的地方点击。如果该位置现在落在服务器自己的某个窗口或某个敏感窗口中，调用会在比对实时元素之前就被拒绝。 | `INVALID_PARAMS`、`STALE_ELEMENT`、`POLICY_DENIED` | `aim_at_control`，`tools/aim.rs`；`validate_element_freshness`，`tools/desktop.rs` |
| 8 | 目标不是服务器自己的窗口（控制台、登录页面、授权页面和错误页面、审批对话框、HTTP 模式下服务器的终端，以及标题中含有 `DeskUse · ` 的其他任何窗口；托盘）。 | `POLICY_DENIED` | `ensure_not_self_or_control_window`，`tools/desktop.rs` |
| 9 | 由策略决定：允许、询问（高风险）或拒绝。开启严格审批模式时，带 Enter 或空格键的快捷键会先向 UI Automation 询问哪个控件拥有键盘焦点，并按这个控件评级。 | `POLICY_DENIED` | `PolicyEngine::evaluate_*`，`crates/winuse-security/src/policy.rs` |
| 10 | 默认情况下，判定为“询问”的操作会无需确认直接执行。开启严格审批模式后，它最多等你 60 秒，然后重复检查第 2 步和第 4 步到第 8 步：如果目标已经不是你批准的那个，就什么都不做。 | `APPROVAL_DENIED`、`APPROVAL_TIMEOUT`、`STALE_ELEMENT` | `enforce_policy`，`tools.rs`；`aim_again`，`tools/aim.rs`；`ApprovalBroker`，`crates/winuse-security/src/approval.rs` |
| 11 | Windows 允许真实的鼠标和键盘输入通过。以管理员身份运行的程序在最前面时，或桌面锁定时，Windows 不允许。在后台工作时，只看目标窗口所属的程序。 | `INPUT_BLOCKED` | `crates/winuse-win32/src/rights.rs`、`input.rs` |

Shell、文件、文档和浏览器操作会跳过窗口检查。它们要通过第 1 步和第 2 步，并检查自己的工具组是否已在 `config.json` 中启用。大多数随后进入策略检查（第 9 步和第 10 步）。例外情况：`fs_list`、`shell_read`、`shell_kill`、`sys_list_processes`、`browser_list_tabs` 和 `browser_dom_snapshot` 不调用策略（`browser_dom_snapshot` 会拒绝标题敏感的标签页）；`browser_scrape` 只做固定的 URL 检查（只允许 `http` 或 `https`，并且绝不能是环回地址，也不能是解析到环回地址的主机名）。`browser_navigate` 由策略评级，方式与用 `launch_app` 打开同一个 URL 相同：只允许 `http` 或 `https`，绝不能是服务器自己的控制台、API 或 OAuth 页面，环回地址或解析到环回地址的主机名属于高风险。策略级别 L0 到 L4 以及每种操作的评级，见[安全模型](./security-model.md)和[策略参考](../reference/policy.md)。

使用真实输入的操作运行期间，会开启一个“控制会话”：你在物理鼠标或键盘上的输入会结束这个操作，并把引擎切换为“已让位”状态，直到控制权交还（[保持掌控](./human-control.md)）。负责监视这些输入的守护组件和 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 紧急停止快捷键运行在独立的线程上（`DesktopGuardHandle`，`crates/winuse-win32/src/guards.rs`）。同一个线程还接收桌面上其他服务器传来的消息：停止、恢复、“只看不动”和更改后的设置（`neighbours.rs`）。[实时浮层](./human-control.md#the-live-overlay)另有自己的线程。它会收到关于当前情况的简短通知（`LiveCue`，`crates/winuse-common/src/live.rs`），只负责绘制；没有操作会等它。

调用运行或等待期间，客户端可以[撤回它](./human-control.md#taking-a-call-back)。操作会立即中止，并松开所有按键和鼠标按钮。

## 操作如何执行

图形界面操作会经过隔离管理器（`crates/winuse-isolation/src/lib.rs`）。在默认的 `host` 模式下，宿主驱动直接调用 Win32 层。服务器会优先尝试不移动你鼠标的方式。

| 操作 | 依次尝试的方式 |
| --- | --- |
| 点击用编号或名称指定的控件（单次左键点击，不带 `modifiers` 或 `hold_ms`，`prefer_cursorless` 开启，即默认值） | 1. UI Automation `Invoke`、`Toggle` 或 `SelectionItem`；带有子菜单的菜单项会被展开，如果已经展开则会收起（不移动光标）。列表、表格或树中的条目留给第 3 种方式，像人手点击一样选中它；由 Windows 绘制的菜单、WPF 程序中的复选框一类的控件也留给第 3 种方式。2. 对于拥有自己窗口句柄的 Win32 按钮：发送后台点击消息。3. 真实的 `SendInput` 点击。如果第 1 种方式已经开始、随后超时，就不再尝试回退，以免点击两次。 |
| 选择菜单项（`menu`） | 菜单由 Windows 绘制时：向程序发送打开菜单、选中菜单项时会产生的窗口消息，屏幕上不会显示菜单。其他菜单，或者 `prefer_cursorless` 关闭时：沿路径逐项点击。 |
| 按坐标点击，或点击 OCR 找到的文字；右键、中键或双击；按住按键或鼠标按钮的点击 | 真实的 `SendInput` 点击。 |
| 向用编号或名称指定的控件输入 | 1. UI Automation `SetValue`（仅在没有 `press_enter`，并且输入框为空或由 `clear_first` 替换原有文字时）。2. 对于拥有自己窗口句柄、内容为空且没有 `clear_first` 的 Win32 编辑框：后台字符消息。3. 聚焦窗口，点击该控件，确认键盘焦点不在密码框中；有 `clear_first` 时全选并删除，没有时移到末尾，然后用 `SendInput` 输入（并按 Enter）。 |
| 不指定控件输入 | 如果给了 `x` 和 `y`，先在该点真实点击一次；如果没有给，先检查当前拥有键盘焦点的控件，向密码框输入会被拒绝。然后用 `SendInput` 向当前拥有焦点的窗口输入。 |
| 快捷键 | `SendInput` 组合键；调用中有要求时，会重复按或按住。 |
| 移动指针 | 移动真实的指针并停在那里，用于会自动弹出的菜单和提示。 |
| 滚动 | 尽可能对元素使用 UI Automation 滚动，否则使用鼠标滚轮：给了位置就在该位置滚动；没有给时，指针在窗口上就在指针处滚动，否则在窗口中央滚动。 |
| 拖拽 | 从起点到终点真实移动鼠标，途经 `via` 中的各点；如果拖拽过程中你使用鼠标或键盘、触发停止或接管，就会松开按钮。 |
| 启动应用或 URL、窗口控制、剪贴板 | `crates/winuse-win32/src/input.rs` 和 `dpi.rs` 中的 Win32 调用。 |

结果中会注明所用的方法（例如 `send_input` 或 UI Automation 的某个控件模式）。真实输入运行期间，你的鼠标和键盘是与 AI 共用的。点击、滚动或输入之后，指针会回到你原来放置的位置（策略中的 `restore_cursor_after_fallback`）。

**在后台。** 使用 `background: true` 时，窗口留在你的窗口后面，在原处接受操作。目标在这个窗口内部查找，而不是按屏幕上的某个点查找。只要程序接受窗口消息（也就是 Windows 把点击、按键或滚轮转换成的那种消息），就向它发送窗口消息：传统控件、浏览器页面、Qt 和大部分 Windows Forms 都是这样。对于页面，会先询问页面中是否有别的内容盖住了这个控件。WPF 和 Microsoft Store 的应用不接受这种消息，所以由 UI Automation 请控件自己执行操作。如果程序在此期间自己跳到最前面，会被放回后面，除非你自己切换到了别的窗口。图片取自窗口本身。只有真实输入才能完成的事，会以 `NOT_SUPPORTED` 被拒绝，不会执行任何操作，也不会回退到鼠标，除非你在设置中选择了优先在后台工作，而调用没有写明 `background`。策略和审批所用的代码与操作最前面的窗口时相同。相关代码在 `crates/winuse-mcp/src/tools/behind` 和 `crates/winuse-win32/src/behind.rs`；它能做什么、不能做什么，见[操作指南](../guides/work-in-background.md)。

Shell 会话（PowerShell、`pwsh` 或 `cmd`）、文件工具以及文档读写器位于 `crates/winuse-sys`。Chrome DevTools 客户端和网页抓取器位于 `crates/winuse-browser`。它们始终在宿主机上运行，任何隔离模式下都是如此（[隔离模式](./isolation-modes.md)）。Shell 会话和被跟踪的启动进程会放进 Windows 作业对象（Job Object），以便紧急停止、接管或服务器关闭时能结束它们；这只是为了结束进程，不是沙箱。

## 返回给客户端的内容

每个工具结果都是普通的 MCP 结果：一个 `content` 列表和 `isError`。

- **成功：** 文本（JSON），对于 `observe` 和图形界面操作还会附带一张图片。屏幕文字、窗口列表、`find` 和 `read` 的返回内容、剪贴板文本、Chrome 标签页列表和浏览器页面文本会用 `<UNTRUSTED_DESKTOP_OBSERVATION>` 包裹。文件、文档和 Shell 输出不包裹。
- **图形界面操作之后：** 一张在画面稳定后截取的新截图（[如何判断](./observation.md#the-screenshot-after-each-action)），以及它的 `observation_id`、`image_size`、`capture_rect` 和前台窗口（在后台工作时，则是所操作的窗口）；`hit` 写明用到了哪个控件，`screen` 说明是否有变化、变化在哪里。这张截图会遮蔽敏感窗口；密码框则只有在 UI Automation 及时响应，或者不久前见过这些密码框时才会遮蔽（[详情](./observation.md#the-screenshot-after-each-action)）。
- **失败：** 一个文本项，内容为 `{"error": "<CODE>", "message": "...", "elapsed_ms": ...}`，并带有 `isError: true`。如果有多个控件符合同一个名称，或者菜单中没有所要的那一项，会用第二个文本项列出实际有哪些，并标记为不可信内容。错误码见[错误码参考](../reference/error-codes.md)。
- **脱敏：** 元素名称和值、窗口标题、剪贴板读取结果，文件、文档和 CSV 内容，搜索结果、Shell 输出、浏览器页面文本和抓取的文本，在返回之前都会按策略中的密钥格式以及服务器自己的令牌和密钥进行脱敏。Chrome 标签页的标题和地址同样会被脱敏，标签页列表中也不会返回 Chrome 的 DevTools WebSocket 地址；不过 AI 可以在标签页中打开 Chrome 的调试地址并读取它。参见[隐私](./privacy.md)。

## DPI 与多显示器

服务器以物理像素工作（Per-Monitor DPI 感知 v2）。模型以截图像素发送坐标，服务器通过对应的观测把坐标映射回去。多显示器混合 DPI 的配置未测试。详情：[截图与屏幕识别](./observation.md#dpi-and-multiple-monitors)。

## 内存中保存的状态

`RuntimeState`（`crates/winuse-common/src/state.rs`）由进程的所有部分共享。它保存：

- 引擎状态（就绪、忙碌、人工接管、用户让位、紧急停止）、停止是否针对所有服务器，以及 AI 是否只能查看；
- 最近 24 次观测（`element_id` 的有效期为 60 秒）；
- 最近 300 个操作（控制台中显示的操作日志）；
- 6 位配对码和控制台密钥；
- 隧道状态。

这些都不会写入磁盘，服务器停止后即丢失。服务器的日志输出到 stderr。磁盘上只有数据目录中的 `config.json`、`policy.yaml`、OAuth 存储、隧道状态、已保存的[配方](../guides/recipes.md)，以及 HTTP 模式下的 `logs\mcp-http.log`：发往 MCP 和 OAuth 端点的每个请求记一行，不含参数和结果；还有 `console-address.txt`，保存控制台的地址，供第二次启动时使用（[配置参考](../reference/config.md)）。

## 各个 crate

工作区包含 8 个 Rust crate 和 1 个 Go 程序。

| Crate | 内容 | 依赖 |
| --- | --- | --- |
| `winuse-common` | 配置（`AppConfig`）、运行时状态、数据模型、错误码、界面文字、技能包构建器 | 不依赖其他 crate |
| `winuse-security` | 策略引擎、审批代理、OAuth 2.1 服务器和配对码、文本脱敏、不可信内容标记 | `winuse-common` |
| `winuse-win32` | 截屏、UI Automation、OCR、编号标记、输入、在后台工作、DPI 和显示器、守护组件（快捷键、钩子、审批对话框）、同一桌面上多个服务器之间的消息传递、实时浮层、托盘、开机自启动、单实例锁 | `winuse-common`、`winuse-security` |
| `winuse-sys` | Shell 会话、文件工具、Excel/Word/PDF/CSV | `winuse-common` |
| `winuse-browser` | Chrome DevTools 客户端、HTML 抓取器 | `winuse-common` |
| `winuse-isolation` | `IsolationDriver` trait、宿主驱动、Guest Agent（来宾代理）驱动 | `winuse-common`、`winuse-security`、`winuse-win32` |
| `winuse-mcp` | 工具定义和分发（`tools.rs` 和 `tools/`）、JSON-RPC（`protocol.rs`）、stdio、HTTP 服务器和控制台、隧道、Guest Agent 服务端 | 以上全部 |
| `winuse-cli` | `deskuse` 程序：命令行、启动时的组装（`src/main.rs`） | 以上全部 |
| `sidecars/tsfunnel`（Go） | `deskuse-tsfunnel.exe`：内嵌的 Tailscale 节点，通过 Funnel 对外提供本地 HTTP 服务器 | 独立程序 |

建议从 `crates/winuse-cli/src/main.rs`（各部分如何启动）和 `crates/winuse-mcp/src/tools.rs` 以及 `tools/` 中的文件（所有工具和所有检查）开始读。构建和测试见[从源码构建](../guides/build-from-source.md)。

## 相关页面

- [核心概念](./index.md)
- [截图与屏幕识别](./observation.md)
- [Windows 上的 Computer Use 是什么？](./computer-use.md)
- [安全模型](./security-model.md)
