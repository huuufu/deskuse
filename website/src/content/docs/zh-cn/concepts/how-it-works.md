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

1. **观测。** AI 调用 `observe`。服务器返回一张带编号标记的截图和一份元素列表（[截图与屏幕识别](./observation.md)）。
2. **决策。** AI 客户端里的模型选出一个操作，例如“点击元素 7”。这一步发生在 DeskUse 之外。
3. **执行。** AI 调用 `click`、`type`、`hotkey` 等，或者 Shell、文件、文档、浏览器操作。服务器先检查，再执行，并附上一张新截图。
4. **检查。** 模型查看新截图后继续，或者再观测一次。

默认情况下，AI 客户端只看到一个统一工具 `deskuse`，并在参数中传入操作名（`action: "observe"`）。加上 `--full-tools` 后，服务器会列出 35 个工具：`deskuse` 加上 34 个独立工具。两种方式运行的是同一套代码。参见[工具参考](../reference/tools.md)。

## 架构

![一次工具调用的示意图：AI 客户端通过 stdio，或者经由可选的隧道、通过带 OAuth 的 HTTPS，连接到你电脑上的 MCP 服务器；调用要先通过各项检查（停止状态、你最近的输入、窗口焦点、元素是否仍然有效）和策略（始终拒绝、询问、直接执行）；被允许的调用会交给桌面（观测：截图、UI Automation、OCR、编号标记；执行：先用 UI Automation，再用窗口消息，最后用鼠标和键盘），或者交给 Shell、文件、文档和 Chrome；结果和一张截图返回给客户端。属于你的那一行包括紧急停止 Ctrl+Alt+F12、用于配对、审批和恢复的控制台与托盘，以及由你的鼠标或键盘输入引起的暂停。](../../../../assets/docs/concepts/how-it-works.png)

*示意图，不是截图。图中有所简化：你自己的鼠标或键盘输入只在 AI 发送输入期间才会让 AI 暂停（在两次操作之间，它会让 1.5 秒内的下一次输入操作以 `USER_CONTROL` 失败），而且“询问”只有在加上 `--strict-approvals` 时才会变成提示，正如图中的虚线所示。*

### 传输方式

两种传输方式共用同一个 JSON-RPC 分发器和同一个工具注册表，它们在启动时根据 `config.json` 构建一次。客户端类型不会影响列出哪些工具。

| | stdio | Streamable HTTP |
| --- | --- | --- |
| 由谁启动 | AI 客户端，执行 `deskuse.exe serve --stdio` | 你（双击、启动器、开机自启动或 `serve`） |
| 传输格式 | stdin 和 stdout 上每行一条 JSON-RPC 消息；日志输出到 stderr | 默认在 `127.0.0.1:18765` 上 `POST /mcp`；JSON 响应；`GET /mcp` 返回 405（没有服务器发起的流） |
| 认证 | 无（进程是客户端自己启动的） | Bearer 令牌：OAuth 访问令牌；在直接的环回连接上也可以用本地 Bearer 令牌 |
| 公网地址 | 无 | 可选隧道：随包附带的 `deskuse-tsfunnel.exe` 边车程序（Tailscale Funnel）、已安装的 Tailscale 客户端，或 `cloudflared` |
| 控制台、托盘、配对码 | 无 | 有 |
| 加上 `--strict-approvals` 时的审批提示 | 无法应答：高风险操作在 60 秒后失败 | 原生对话框和控制台中的卡片 |
| 紧急停止快捷键和人工让位 | 有，除非加了 `--no-guards` | 有，除非加了 `--no-guards` |
| 代码 | `crates/winuse-mcp/src/stdio.rs` | `crates/winuse-mcp/src/http_server.rs`、`tunnel.rs`；OAuth 在 `crates/winuse-security/src/oauth.rs` |

支持的 MCP 协议版本为 `2024-11-05`、`2025-03-26` 和 `2025-06-18`。服务器只提供工具：资源列表和提示词列表都是空的。远程访问、OAuth 和配对码的说明见[远程认证](./remote-auth.md)和[远程访问](../guides/remote-access.md)。HTTP 路由列在 [HTTP 参考](../reference/http-api.md)中。

## 执行操作前的检查

`click` 这样的图形界面写操作会按以下顺序通过这些检查。第一项未通过的检查会以错误码终止这次调用，不会有任何点击或输入。

| # | 检查 | 失败时的错误 | 代码位置 |
| --- | --- | --- | --- |
| 0 | 同一时间只运行一个图形界面操作（进程级锁）。 | （等待） | `ToolRegistry` 中的 `gui_lock`，`crates/winuse-mcp/src/tools.rs` |
| 1 | 引擎没有处于停止、接管或让位状态。 | `EMERGENCY_STOPPED`、`HUMAN_TAKEOVER`、`USER_CONTROL` | `RuntimeState::ensure_can_act`，`crates/winuse-common/src/state.rs`；在 `dispatch_single` 开头调用 |
| 2 | 过去 1.5 秒内你没有使用过鼠标或键盘（仅针对点击、输入、快捷键、滚动和拖拽）。 | `USER_CONTROL` | `check_human_yield_cooldown`，`tools.rs` |
| 3 | `observation_id` 和 `element_id` 存在，而且足够新。 | `STALE_OBSERVATION_ID`、`ELEMENT_NOT_FOUND` | `resolve_observation_for_element`，`tools.rs` |
| 4 | `target_window` 恰好匹配一个窗口，该窗口会被切到前台并经过确认。未指定目标时，拒绝向 AI 聊天所在的浏览器标签页发送键盘输入。 | `AMBIGUOUS`、`FOCUS_FAILED`、`WINDOW_NOT_FOUND` | `ensure_target_window_foreground`，`tools.rs`；`is_ai_host_browser_window`，`crates/winuse-win32/src/dpi.rs` |
| 5 | 目标点位于真实的显示器上，没有被其他窗口遮挡，而且该位置的实时元素仍与编号元素一致。如果编号元素的位置现在落在服务器自己的某个窗口或某个敏感窗口中，调用会在比对实时元素之前就被拒绝。 | `INVALID_PARAMS`、`STALE_ELEMENT`、`POLICY_DENIED` | `validate_host_screen_point`、`verify_point_matches_target_window`、`validate_element_freshness`，`tools.rs` |
| 6 | 目标不是服务器自己的窗口（控制台、登录页面、授权页面和错误页面、审批对话框、HTTP 模式下服务器的终端，以及标题中含有 `DeskUse · ` 的其他任何窗口；托盘）。 | `POLICY_DENIED` | `ensure_not_self_or_control_window`，`tools.rs` |
| 7 | 由策略决定：允许、询问（高风险）或拒绝。开启严格审批模式时，带 Enter 或空格键的快捷键会先向 UI Automation 询问哪个控件拥有键盘焦点，并按这个控件评级。 | `POLICY_DENIED` | `PolicyEngine::evaluate_*`，`crates/winuse-security/src/policy.rs` |
| 8 | 默认情况下，判定为“询问”的操作会无需确认直接执行。开启严格审批模式后，它最多等你 60 秒，然后重新检查第 1 步。 | `APPROVAL_DENIED`、`APPROVAL_TIMEOUT` | `enforce_policy`，`tools.rs`；`ApprovalBroker`，`crates/winuse-security/src/approval.rs` |

Shell、文件、文档和浏览器操作会跳过窗口检查。它们要通过第 1 步，并检查自己的工具组是否已在 `config.json` 中启用。大多数随后进入策略检查（第 7 步和第 8 步）。例外情况：`fs_list`、`shell_read`、`shell_kill`、`sys_list_processes`、`browser_list_tabs` 和 `browser_dom_snapshot` 不调用策略（`browser_dom_snapshot` 会拒绝标题敏感的标签页）；`browser_scrape` 只做固定的 URL 检查（只允许 `http` 或 `https`，并且绝不能是环回地址，也不能是解析到环回地址的主机名）。`browser_navigate` 由策略评级，方式与用 `launch_app` 打开同一个 URL 相同：只允许 `http` 或 `https`，绝不能是服务器自己的控制台、API 或 OAuth 页面，环回地址或解析到环回地址的主机名属于高风险。策略级别 L0 到 L4 以及每种操作的评级，见[安全模型](./security-model.md)和[策略参考](../reference/policy.md)。

操作运行期间会开启一个“控制会话”：主显示器四周显示琥珀色边框，你在物理鼠标或键盘上的输入会把引擎切换为“已让位”状态，直到你恢复为止（[紧急停止与人工让位](./human-control.md)）。负责监视这些输入的守护组件和 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 紧急停止快捷键运行在独立的线程上（`DesktopGuardHandle`，`crates/winuse-win32/src/guards.rs`）。

## 操作如何执行

图形界面操作会经过隔离管理器（`crates/winuse-isolation/src/lib.rs`）。在默认的 `host` 模式下，宿主驱动直接调用 Win32 层。服务器会优先尝试不移动你鼠标的方式。

| 操作 | 依次尝试的方式 |
| --- | --- |
| 点击编号元素（单次左键点击，`prefer_cursorless` 开启，即默认值） | 1. UI Automation `Invoke`、`Toggle` 或 `SelectionItem`（不移动光标）。2. 对于拥有自己窗口句柄的 Win32 按钮：发送后台点击消息。3. 真实的 `SendInput` 点击。如果第 1 种方式已经开始、随后超时，就不再尝试回退，以免点击两次。 |
| 按坐标点击；右键、中键或双击 | 真实的 `SendInput` 点击。 |
| 向编号元素输入 | 1. UI Automation `SetValue`（仅在没有 `press_enter` 时）。2. 对于拥有自己窗口句柄且没有 `clear_first` 的 Win32 编辑框：后台字符消息。3. 聚焦窗口，点击该元素，视需要全选并删除，然后用 `SendInput` 输入（并按 Enter）。 |
| 不指定元素输入 | 如果给了 `x` 和 `y`，先在该点真实点击一次；如果没有给，先检查当前拥有键盘焦点的控件，向密码框输入会被拒绝。然后用 `SendInput` 向当前拥有焦点的窗口输入。 |
| 快捷键 | `SendInput` 组合键。 |
| 滚动 | 尽可能对元素使用 UI Automation 滚动，否则使用鼠标滚轮。 |
| 拖拽 | 在两点之间真实移动鼠标；如果拖拽过程中你触发停止或接管，拖拽就会中止。 |
| 启动应用或 URL、窗口控制、剪贴板 | `crates/winuse-win32/src/input.rs` 和 `dpi.rs` 中的 Win32 调用。 |

结果中会注明所用的方法（例如 `send_input` 或 UI Automation 的某个控件模式）。真实输入运行期间，你的鼠标和键盘是与 AI 共用的。

Shell 会话（PowerShell、`pwsh` 或 `cmd`）、文件工具以及文档读写器位于 `crates/winuse-sys`。Chrome DevTools 客户端和网页抓取器位于 `crates/winuse-browser`。它们始终在宿主机上运行，任何隔离模式下都是如此（[隔离模式](./isolation-modes.md)）。Shell 会话和被跟踪的启动进程会放进 Windows 作业对象（Job Object），以便紧急停止、接管或服务器关闭时能结束它们；这只是为了结束进程，不是沙箱。

## 返回给客户端的内容

每个工具结果都是普通的 MCP 结果：一个 `content` 列表和 `isError`。

- **成功：** 文本（JSON），对于 `observe` 和图形界面操作还会附带一张图片。屏幕文字、窗口列表、剪贴板读取结果、Chrome 标签页列表和浏览器页面文本会用 `<UNTRUSTED_DESKTOP_OBSERVATION>` 包裹。文件、文档和 Shell 输出不包裹。
- **图形界面操作之后：** 一张新截图，以及它的 `observation_id`、`image_size`、`capture_rect` 和前台窗口，在等待 `wait_after_ms`（默认 180 ms）之后截取。这张截图会遮蔽敏感窗口；密码框则只有在 UI Automation 及时响应，或者不久前见过这些密码框时才会遮蔽（[详情](./observation.md#the-screenshot-after-each-action)）。
- **失败：** 一个文本项，内容为 `{"error": "<CODE>", "message": "...", "elapsed_ms": ...}`，并带有 `isError: true`。错误码见[错误码参考](../reference/error-codes.md)。
- **脱敏：** 元素名称和值、窗口标题、剪贴板读取结果，文件、文档和 CSV 内容，搜索结果、Shell 输出、浏览器页面文本和抓取的文本，在返回之前都会按策略中的密钥格式以及服务器自己的令牌和密钥进行脱敏。Chrome 标签页的标题和地址同样会被脱敏，标签页列表中也不会返回 Chrome 的 DevTools WebSocket 地址；不过 AI 可以在标签页中打开 Chrome 的调试地址并读取它。参见[隐私](./privacy.md)。

## DPI 与多显示器

服务器以物理像素工作（Per-Monitor DPI 感知 v2）。模型以截图像素发送坐标，服务器通过对应的观测把坐标映射回去。多显示器混合 DPI 的配置未测试。详情：[截图与屏幕识别](./observation.md#dpi-and-multiple-monitors)。

## 内存中保存的状态

`RuntimeState`（`crates/winuse-common/src/state.rs`）由进程的所有部分共享。它保存：

- 引擎状态（就绪、忙碌、人工接管、用户让位、紧急停止）；
- 最近 24 次观测（`element_id` 的有效期为 60 秒）；
- 最近 300 个操作（控制台中显示的操作日志）；
- 6 位配对码和控制台密钥；
- 隧道状态。

这些都不会写入磁盘，服务器停止后即丢失。服务器的日志输出到 stderr。磁盘上只有数据目录中的 `config.json`、`policy.yaml`、OAuth 存储、隧道状态，以及 HTTP 模式下的 `logs\mcp-http.log`：发往 MCP 和 OAuth 端点的每个请求记一行，不含参数和结果（[配置参考](../reference/config.md)）。

## 各个 crate

工作区包含 8 个 Rust crate 和 1 个 Go 程序。

| Crate | 内容 | 依赖 |
| --- | --- | --- |
| `winuse-common` | 配置（`AppConfig`）、运行时状态、数据模型、错误码、界面文字、技能包构建器 | 不依赖其他 crate |
| `winuse-security` | 策略引擎、审批代理、OAuth 2.1 服务器和配对码、文本脱敏、不可信内容标记 | `winuse-common` |
| `winuse-win32` | 截屏、UI Automation、OCR、编号标记、输入、DPI 和显示器、守护组件（快捷键、钩子、琥珀色边框、审批对话框）、托盘、开机自启动、单实例锁 | `winuse-common`、`winuse-security` |
| `winuse-sys` | Shell 会话、文件工具、Excel/Word/PDF/CSV | `winuse-common` |
| `winuse-browser` | Chrome DevTools 客户端、HTML 抓取器 | `winuse-common` |
| `winuse-isolation` | `IsolationDriver` trait、宿主驱动、Guest Agent（来宾代理）驱动 | `winuse-common`、`winuse-security`、`winuse-win32` |
| `winuse-mcp` | 工具定义和分发（`tools.rs`）、JSON-RPC（`protocol.rs`）、stdio、HTTP 服务器和控制台、隧道、Guest Agent 服务端 | 以上全部 |
| `winuse-cli` | `deskuse` 程序：命令行、启动时的组装（`src/main.rs`） | 以上全部 |
| `sidecars/tsfunnel`（Go） | `deskuse-tsfunnel.exe`：内嵌的 Tailscale 节点，通过 Funnel 对外提供本地 HTTP 服务器 | 独立程序 |

建议从 `crates/winuse-cli/src/main.rs`（各部分如何启动）和 `crates/winuse-mcp/src/tools.rs`（所有工具和所有检查）开始读。构建和测试见[从源码构建](../guides/build-from-source.md)。

## 相关页面

- [核心概念](./index.md)
- [截图与屏幕识别](./observation.md)
- [Windows 上的 Computer Use 是什么？](./computer-use.md)
- [安全模型](./security-model.md)
