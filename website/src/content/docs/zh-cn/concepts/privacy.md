---
title: "哪些数据会离开你的电脑：截图、文本与脱敏"
description: "DeskUse 会把什么发给 AI 客户端，发送前遮蔽或脱敏了什么，又有什么藏不住：屏幕上能看到的一切都会以图片形式发出。"
sidebar:
  label: "隐私与脱敏"
  order: 60
---

AI 通过 DeskUse 观测到的一切，包括你的屏幕截图，都会发送给你的 AI 客户端，再由客户端发给它的模型提供商；服务器会涂黑密码管理器，涂黑密码框（有下文所述的限制），并从文本中清除已知格式的密钥，但屏幕上能看到的其他任何内容都会以图片形式发出。

## 数据去了哪里

```text
your screen, files, shell ──► DeskUse (on your PC) ──► your AI client ──► the client's model provider
```

- **服务器**运行在你的电脑上。它通过 stdio 或 HTTPS，把观测结果、工具输出和截图发给调用它的 AI 客户端。
- **AI 客户端**（Claude Code、Gemini 应用等）把它们传给自己的模型。客户端和提供商会保存什么、保存多久，由它们自己的条款决定。服务器无法控制。
- **经过隧道时**，数据在发往云端客户端的途中还会经过隧道提供商（Tailscale 或 Cloudflare）。

服务器自己的代码不发送使用数据和崩溃报告，也不检查更新：2026-12-03 的一次源码审计发现，只有在 AI 客户端调用浏览器工具、你运行 `doctor`，以及使用隧道时，才会产生对外连接。使用内置隧道时，随附的辅助程序 `deskuse-tsfunnel.exe` 会运行一个 Tailscale 节点：它连接 Tailscale 的协调服务器和中继服务器，向 Let's Encrypt 申请 HTTPS 证书，并把 Tailscale 自己的客户端日志上传到 `log.tailscale.com`。Tailscale 的库会读取一个用于选择退出的变量 `TS_NO_LOGS_NO_SUPPORT=true`，辅助程序会从服务器的环境中继承它（这是从库的代码中读出来的，未测试）。AI 观测到的截图和文本会发给你的 AI 客户端及其模型提供商；经过隧道时，它们还会经过 Tailscale 或 Cloudflare。

服务器自身只在内存中保存最近 24 次观测和最近 300 条操作日志；服务器退出后它们就没有了。操作日志记录每次调用针对什么：路径、命令、地址、控件或窗口。其中没有输入和写入的文字；如果按下的键会输入一个字符，也不会写明是哪个字符。[实时浮层](./human-control.md#the-live-overlay)不保存任何内容。服务器的日志输出到标准错误流，不写入文件。HTTP 模式下，它还会把发往 MCP 和 OAuth 端点的每个请求在数据目录的 `logs\mcp-http.log` 中记一行：时间、方法、路径、JSON-RPC 方法和工具动作、会话 ID 的前 8 个字符、状态码、大小、耗时和 User-Agent，不含参数、结果和令牌。在 stdio 模式下，你的 AI 客户端会收到标准错误流，并可能把它保存在自己的日志中。

## 截图

一次 `observe` 调用会返回一个显示器或一个窗口的 JPEG（或 PNG）图像，缩放到最长边不超过 1280 像素。默认情况下，`click`、`move`、`type`、`hotkey`、`scroll`、`drag`、`focus_window`、`launch_app` 和 `batch` 操作，等待某个控件、窗口或变化的 `wait`，以及除 `lock_target` 和 `unlock_target` 以外的 `window_control` 操作，也会返回一张新截图（可以在单次调用中用 `return_screenshot: false` 关闭）。`zoom` 返回屏幕一小部分的全分辨率图像，所以能看到缩放后的截图中看不清的细节。`batch` 返回一张图片，显示最后一步的结果：屏幕，或者 Chrome 中的页面。只包含文件和命令的 `batch` 不返回图片，但它的结果仍会按程序和标题写明位于前台的窗口。[后台操作](../guides/work-in-background.md)只返回所操作窗口的图片，也不会写明位于前台的窗口。等待固定时间或等待文件的 `wait`，只有在设置了 `return_screenshot: true` 时才返回截图。如果剪贴板上复制的是图片，读取剪贴板会返回这张图片。

**在图像离开服务器之前遮蔽：**

| 内容 | 识别方式 | 在哪些截图中遮蔽 |
| --- | --- | --- |
| 密码管理器：1Password、Bitwarden、KeePass、KeePassXC、Enpass、LastPass、Dashlane | 程序名称（`blocked_processes`） | 每张截图 |
| Windows 凭据、UAC 和登录提示 | 程序名称（`credentialuibroker.exe`、`consent.exe`、`logonui.exe`） | 每张截图 |
| 标题匹配敏感模式的窗口（password manager、vault unlocked、recovery key 或 recovery phrase、seed phrase、private key，以及日语和中文中的同类短语） | 窗口标题 | 每张截图 |
| 服务器自己的窗口，包括它的控制台、登录页面、OAuth 授权页面和错误页面、审批对话框，以及显示其启动输出的终端（HTTP 模式） | 进程、托盘窗口类、窗口标题 | 每张截图 |
| 密码框 | UI Automation 报告该字段为密码框 | 完整的 `observe`；操作后的截图仅在 UI Automation 及时响应或不久前见过这些密码框时遮蔽；仅限正在读取的窗口 |

被遮蔽的区域会在图像发出之前填充为带红边的深色矩形。对于敏感窗口，这一步发生在 OCR 运行之前，它们的界面元素也会从元素列表中移除。`zoom`，以及 `find` 和 `read` 从像素中取得的文字，会隐藏同样的位置。密码框在列表中显示为不带值的 `[PASSWORD_FIELD]`。

**不遮蔽：**

- 屏幕上的其他一切：邮件、聊天、文档、银行页面、照片、通知、其他人的名字。
- 操作后附带的截图中的密码框：如果 UI Automation 没有及时响应，而且不久前也没有在该窗口中见过这些密码框，例如在操作之后才刚出现的登录表单（[确切规则](./observation.md#the-screenshot-after-each-action)）；以及正在读取的窗口之外其他窗口中的密码框。
- 在浏览器标签页中运行的密码管理器或密码库，除非它的窗口标题匹配敏感模式。程序规则只能看到 `chrome.exe` 或 `msedge.exe`。
- 以纯文本显示的密钥，例如编辑器中的 API 密钥或网页上的银行卡号。**没有任何检查会在像素中查找个人数据。**
- 剪贴板上的图片。它会原样返回。

敏感窗口在露出的地方会被隐藏。被另一个窗口盖住的部分保持原样，但前提是确定那个窗口不会透出任何内容：带标题栏的普通窗口和浏览器窗口算遮盖物；终端、透明窗口和刚打开的窗口不算。无法确定时，这个位置会被涂黑，连同盖在上面的内容（[确切规则](./observation.md#2-sensitive-windows)）。

服务器自己的控制台、登录页面、授权页面和错误页面、审批对话框，以及 HTTP 模式下显示启动输出的终端，是按标题前缀 `DeskUse · `（它们的标题都以这个前缀开头，后面接什么都一样）以及早期版本中的标题来识别的；这些页面会要求浏览器不要翻译它们。显示控制台的浏览器标签页，只有当它的标题正是浏览器窗口的标题时才受保护；标题中不再含有这个前缀时（用浏览器的“为窗口命名”改过名的窗口、会重命名标签页或改写分隔符的扩展程序、不理会页面“请勿翻译”要求的翻译工具），它也不受保护。标题中含有这个前缀的其他任何窗口也会被遮蔽。被遮蔽窗口的实时缩略图（任务视图、Alt+Tab、任务栏预览）不会被遮蔽。

## `find` 和 `read` 能查看什么

这两个操作返回的内容比截图显示的多，所以可能有更多数据随它们离开你的电脑：

- `read` 返回整个窗口或控件的文字，包括滚动到可见范围之外的部分：页面或文档的其余内容、终端之前的输出。每次调用最多发出 40,000 个字符，AI 可以接着请求下一部分。
- `find`，以及所有用名称指定目标的操作，会查找一个窗口中的所有控件。最多列出 20 个匹配的控件，连同它们的名称和输入框里的内容。
- 两者都不要求窗口在最前面。窗口被其他窗口遮住时，像素中的文字从窗口本身读取。

它们拒绝的窗口与观测相同：密码管理器、凭据提示、标题敏感的窗口和服务器自己的窗口；这类对话框属于某个普通窗口时也一样。密码框的内容从不读取；可以按名称找到这个输入框。名称和文字会按下文所述进行脱敏，查找时比对的也是脱敏后的文字，所以无法靠查找来猜出被隐藏的密钥。

## 浮层显示什么

[实时浮层](./human-control.md#the-live-overlay)是给坐在电脑前的人看的。它可能显示控件的名称（“正在点击‘保存’”）、所打开程序的名称、快捷键，以及 AI 发来的消息，最多 90 个字符。它从不显示输入的文字、剪贴板文本，或任何与密码框有关的内容。这些都不会保存，也不会发给 AI 客户端：截图中不包含它。

录屏和屏幕共享中也没有它，除非你把 `control_guard.overlay.show_in_recordings` 设为 `true`。那样的话，看到录像的每个人都会看到这些名称和消息。

## 文本脱敏（PII 和密钥）

发送给模型的文本会用正则表达式清理。范围包括 UI Automation 元素的名称和值、`find` 和 `read` 返回的文字、窗口标题、剪贴板文本和所复制文件的名称，文件、文档、Excel 和 CSV 内容，文件搜索结果、Shell 输出、浏览器页面文本、Chrome 标签页标题和地址，以及启动摘要。

| 规则 | 被替换的文本 |
| --- | --- |
| `PRIVATE_KEY` | PEM 私钥块 |
| `OPENAI_OR_API_KEY` | 以 `sk-`、`AIza`、`ghp_`、`xox…-` 开头的密钥 |
| `BANK_CARD` | Visa、Mastercard、银联和 American Express 卡号的格式 |
| `JP_MY_NUMBER` 和 `CN_ID_CARD` | 两种身份证件号码格式，无论界面语言是什么，随附的策略中都同时包含：日本个人编号（My Number）和中国居民身份证号。由早期版本创建的 `policy.yaml` 可能只包含其中一种。 |
| 服务器密钥 | 本地 Bearer 令牌、OAuth 客户端密钥和签名密钥、隧道密钥、Guest Agent（来宾代理）令牌、控制台密钥，以及最近的 OAuth 令牌，只要它们以原文出现在任何地方 |

匹配的内容会变成 `[REDACTED:<RULE>]`；服务器密钥会变成 `[REDACTED:RUNTIME_SECRET]`。

**不清除：** 电子邮件地址、电话号码、邮寄地址、姓名、出生日期、纯文本形式的密码、其他国家的证件号码，以及上面没有列出的任何密钥格式。你可以在 `policy.yaml` 中添加规则（[方法](../guides/customize-policy.md#add-a-redaction-rule)）。设置 `enable_pii_redaction: false` 会关闭表中除服务器密钥以外的所有规则。

## 标记为不可信的内容

来自屏幕或网页的文本会用 `<UNTRUSTED_DESKTOP_OBSERVATION>` 标签包裹：观测结果、`find` 和 `read` 的返回内容、随 `AMBIGUOUS` 错误返回的控件列表、窗口列表、剪贴板文本、操作后截图的数据、`status` 的结果、Chrome 标签页列表，以及 `browser_dom_snapshot` 和 `browser_scrape` 的结果。其中任何看起来像这两个标签之一的文字，无论怎么写，都会被无害化处理。

- 这是给模型的标记，不是过滤器。没有任何机制让模型必须遵守它，服务器在启动时发给客户端的说明也没有解释这个标签。只有可选的 [Gemini 技能](../guides/gemini-skill.md)会告诉模型把其中的内容当作数据。
- 文件内容、文档内容、CSV 结果、Shell 输出、进程列表和文件夹列表**不会**被包裹。错误信息会脱敏，但同样不会被包裹，所以普通窗口的标题可能出现在错误信息中。
- `browser_list_tabs` 的结果，以及 `browser_navigate` 用 `new_tab` 打开的标签页，只包含每个标签页的 ID、类型、标题和 URL；标题和 URL 会被脱敏，结果会被包裹。标题匹配敏感模式的标签页，会以标题 `[REDACTED_SENSITIVE_WINDOW]` 列出（它的 URL 仍会列出），`browser_dom_snapshot` 也会拒绝读取它。任何标签页的 Chrome DevTools WebSocket 地址都不会被返回。但 AI 仍然可以用 `browser_navigate` 在标签页中打开 Chrome 自己的调试地址（这是环回地址，属于高风险，所以默认情况下会无需确认直接执行），再用 `browser_dom_snapshot` 读取这个页面。

这对提示注入意味着什么，参见[威胁模型](./threat-model.md)。

## 磁盘上保存了什么

| 数据目录中的文件 | 内容 | 保护 |
| --- | --- | --- |
| `config.json` | 所有设置和密钥：本地 Bearer 令牌、OAuth 客户端密钥、隧道密钥、Guest Agent 令牌 | 明文 |
| `oauth\store.json` | 已授权的 OAuth 客户端、访问令牌和刷新令牌 | 明文 |
| `policy.yaml` | 你的策略 | 明文 |
| `recipes\` | AI 保存的每个[配方](../guides/recipes.md)一个文件：名称、窗口和各个步骤，包括其中的文本 | 明文；包含疑似密钥的步骤不会被保存。AI 可以用文件工具读取这些文件。你可以在控制台中查看和删除它们 |
| `tsnet_state\` | 随附边车程序的 Tailscale 节点身份 | Tailscale 自己的文件 |
| `logs\mcp-http.log` | HTTP 模式下，发往 MCP 和 OAuth 端点的每个请求一行：方法、路径、JSON-RPC 方法和工具动作、状态码、User-Agent。不含参数、结果和令牌 | 明文；AI 可以用文件工具读取 |
| `console-address.txt` | 在 HTTP 模式下保存本地控制台的地址，供第二次启动时打开。不含密钥 | 明文 |

AI 无法通过它的文件工具读取 `config.json`（以及保存它时写入的副本 `config.json.tmp`）、OAuth 存储或 Tailscale 状态，`fs_search` 会不打开它们就直接跳过；`fs_list` 仍会显示它们的名称和大小。这些文件按路径识别，所以通过硬链接或自定义网络共享以另一个路径暴露出来时，它们不会被拒绝。以你的 Windows 用户身份运行的其他任何程序都可以读取它们。这样的程序还可以用 `config.json` 中的 Bearer 令牌，从本地控制台 API 获取最近 24 张截图和操作日志。服务器从不把截图本身写入磁盘。

请不要让数据目录（默认为 `%LOCALAPPDATA%\DeskUse`）进入云同步、你会分享给别人的备份或错误报告。

## 剪贴板上的文件

AI 可以把文件放到剪贴板上（`clipboard` 加 `paths`）再粘贴，例如作为聊天中的附件。之后它们去哪里，就由那个程序决定了。每个文件都会像 AI 读取文件时那样接受检查：服务器自己的密钥会被拒绝。只有当文件夹中的所有内容都允许读取、文件不超过 5,000 个、而且不含指向其他位置的链接时，才能复制这个文件夹。这需要文件工具（`system_tools.enable_filesystem`）。在此之前不会有任何询问，加上 `--strict-approvals` 也不会；严格审批模式会在发送的那一步询问，也就是点击“发送”或在聊天应用中按 Enter 时（[哪些操作会询问你](../guides/strict-approvals.md#what-asks-you)）。

## 实用建议

1. 在让 AI 观测屏幕之前，关闭或最小化你不想让模型提供商看到的内容。
2. 为 AI 任务单独使用一个浏览器配置文件，里面不要保存你的登录信息。
3. 如果截取一个窗口就够用，请让 AI 只截取这个窗口，而不是整个显示器。只用 `target_window` 做不到这一点：它只会把窗口切到前台，截图仍然显示整个显示器。带上窗口 `hwnd` 的 `observe` 调用会截取该窗口的区域，而不是整个显示器；带上 `target_window` 和 `background: true` 的调用也一样。如果希望每次操作后的截图也只包含这个窗口，请用 `window_control` 操作 `lock_target` 锁定它。
4. 如果只想让 AI 查看而不改动任何东西，请开启**只看不动**（[只看不动](./human-control.md#look-only)）。截图仍然会发送，AI 也仍然可以读取文件。
5. 输入密码或一次性验证码时，请使用人工接管，或者让 AI 调用 `request_human` 操作：接管期间 AI 无法截图（参见[保持掌控](./human-control.md)）。人工接管只对一个服务器有效：如果另一个应用有自己的 DeskUse 服务器，它的 AI 仍然可以查看屏幕，除非你使用紧急停止。不要指望密码框规则能把 AI 挡在登录表单之外：它管得住点击和输入，但管不住快捷键，例如用 <kbd>Ctrl</kbd>+<kbd>V</kbd> 粘贴到拥有焦点的密码框；而且在 `sandbox` 和 `hyperv` 模式下，不检查拥有焦点的控件（[详情](./security-model.md#what-the-table-does-not-say)）。
6. 阅读你的 AI 客户端和模型提供商的数据政策。它们的保留规则适用于每一张截图。

## 相关页面

- [安全模型与默认行为表](./security-model.md)
- [截图与屏幕识别](./observation.md)
- [策略参考：脱敏规则](../reference/policy.md#redaction-rules)
- [核心概念概览](./index.md)
