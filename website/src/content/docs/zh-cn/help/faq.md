---
title: "常见问题：让 AI 操作 Windows 电脑"
description: "Gemini 或 Claude 能控制我的 Windows 电脑吗？安全吗？需要 Python 吗？是 Google 出的吗？关于用 DeskUse 让 AI 操作电脑的简短解答。"
faq: true
sidebar:
  label: "常见问题"
  order: 1
---

关于用 DeskUse 让 AI 客户端控制你的 Windows 电脑的简短解答，每条都附有详细说明页面的链接。

## 关于项目

### DeskUse 是什么？

DeskUse 是一款开源原生 Rust Windows MCP 服务器，让云端 AI 客户端（Gemini 网页端/手机 App、claude.ai、ChatGPT）以及本机 Agent（Claude Code、Codex、Cursor）看见并操作 Windows 电脑：屏幕、鼠标键盘、命令行、文件、Office 文档和 Chrome，无需安装 Python 或 Node.js 运行时。以 MIT 许可证发布。参见 [DeskUse 是什么？](../start/introduction.md)。

### DeskUse 是 Google 出的吗？

不是。DeskUse 是一个独立的开源项目，与 Google 无关联，非官方项目，也没有得到 Google 的认可或赞助。Gemini 应用只是它能连接的多个 AI 客户端之一。参见 [DeskUse 是什么？](../start/introduction.md#what-it-is-not)。

### DeskUse 免费吗？

DeskUse 本身不收费：它是 MIT 许可证下的开源软件。你连接的 AI 客户端和模型可能另有收费；内置的公网 HTTPS 地址需要 Tailscale 账号，其套餐由 Tailscale 决定。参见[远程访问](../guides/remote-access.md)。

### 它和 Windows-MCP 有什么区别？

两者都是在 Windows 上做 Computer Use（让 AI 操作电脑）的 MCP 服务器，但 Windows-MCP 是成熟的项目，基于 Python 和 `uv` 运行，而 DeskUse 是原生程序，无需安装运行时。DeskUse 的不同之处在于截图上的编号标记和离线 OCR 兜底、面向云端应用的内置 OAuth 端点（带配对码），以及 Excel、Word 和 PDF 文件的读取功能。Windows-MCP 在成熟度上领先：用户多得多，有同意对话框，并已收录于 MCP Registry。参见 [DeskUse 与 Windows-MCP 对比](../compare/windows-mcp.md)。

## 连接 AI 客户端

### Gemini 能控制我的 Windows 电脑吗？

能，通过 Gemini 应用的自定义 MCP 应用——Google 官方自带的 Gemini Computer Use 目前仅支持 Mac，DeskUse 通过标准 MCP 把 Windows 桌面接进 Gemini。Google 文档标注的资格条件为年满 18 岁、身在美国、个人 Google 账号、开启历史记录且语言为英语，但截至 2026 年 12 月，部分美国以外地区的个人账号在 Gemini 网页版中也已陆续可见 `+ Custom` 入口。Gemini 从 Google 服务器发起连接，因此需要公网 HTTPS 地址并用电脑上的 6 位配对码批准连接。服务端完整的 OAuth 2.1 + `/mcp` + 桌面操作链路已于 2026-12-07 在 Windows 11 上完成本机端到端实测，不过云端 Gemini 应用本身尚未完成端到端实测。Gemini CLI 和 Antigravity 也可以通过 stdio 在本地启动服务器。参见[用 Gemini 控制 Windows 电脑](../clients/gemini-app.md)。

### Claude、Cursor 或 Codex 能控制我的 Windows 电脑吗？

能：运行 `deskuse.exe connect` 并加上客户端的名称，此后客户端就会通过 stdio 在你的电脑上启动 DeskUse。如果这个命令不支持你的客户端，请手动在它的 MCP 配置中添加一个条目。这种方式不需要账号、隧道，也不开放端口。多个客户端可以同时使用 DeskUse；同一时间只有其中一个使用鼠标和键盘。服务端的 stdio JSON-RPC 2.0 握手与工具列表已于 2026-12-07 在 Windows 11 上完成本机实测；各第三方客户端的配置条目遵循厂商文档中的格式，在有人记录下实际运行之前仍标为“未测试”。参见[快速开始](../start/quickstart.md)和[连接你的 AI 客户端](../clients/index.md)。

### 为什么 AI 客户端里只看到一个工具？

默认情况下，DeskUse 只提供一个工具 `deskuse`，AI 通过它的 `action` 参数选择具体操作；用 `--full-tools` 启动服务器，就会改为列出 41 个工具：`deskuse` 加上 40 个细分工具。只有一个工具能让列表保持简短，而且每个客户端看到的列表都一样。代价是：在客户端里允许一次这个工具，就等于允许了所有操作，从截图到 Shell 命令都包括在内。参见[工具参考](../reference/tools.md#one-tool-or-41)。

### 需要隧道（内网穿透）吗？

只有当你的 AI 客户端运行在你的电脑之外时才需要，比如 Gemini 应用或 claude.ai。同一台电脑上的客户端通过 stdio 启动服务器，不需要网络。如果你从不使用远程客户端，请用 `--tunnel none` 启动服务器，因为默认的隧道模式 `auto` 可能会把它公开到互联网上，比如开启已安装的 Tailscale 客户端的 Funnel。参见[远程访问](../guides/remote-access.md#when-you-need-this)。

### 必须有 Tailscale 账号吗？

只有使用通过 Tailscale Funnel 提供的内置公网 HTTPS 地址时才需要。本地 stdio 客户端不需要任何账号。也可以改用 Cloudflare 隧道或你自己的反向代理来提供地址。参见[远程访问](../guides/remote-access.md)和 [Cloudflare Tunnel](../guides/cloudflare-tunnel.md)。

### 它和 Claude、Codex 自带的 Computer Use 有什么区别？

内置的 Computer Use 只能在各自的应用里使用，而 DeskUse 是一个单独安装的服务器，任何 MCP 客户端都能用。Claude Desktop 和 ChatGPT 桌面应用（配合 Codex）中的内置版本是厂商自家的功能，无需配置，使用每个应用前都会询问，并有厂商支持。DeskUse 提供面向云端应用的远程端点，在同一个工具里提供 Shell、文件和文档操作，还有一份你能读懂的策略文件，但安装、安全防护和更新都要你自己负责。Gemini 应用自己的 Computer Use 只支持 Mac 应用。参见[内置 Computer Use 与 MCP 服务器对比](../compare/built-in-computer-use.md)。

## 安全与隐私

### 让 AI 控制电脑安全吗？

它会以你 Windows 账户的权限，在你真实的电脑上执行真实的操作，而且审批提示默认关闭，所以风险取决于你选择的配置。一小份破坏性操作清单始终拒绝，但这些规则匹配的是文本模式，不是沙箱。熟悉这个工具期间，请开启严格审批模式，关闭敏感窗口；如果需要真正的隔离边界，请在虚拟机或单独的 Windows 账户里运行它。参见[安全模型](../concepts/security-model.md)。

### 哪些操作它不问我就直接执行？

默认情况下，除了一小份始终拒绝的清单，它执行任何操作都不会问你，包括高风险操作，比如点击“删除”、向终端输入或运行 `Remove-Item`。用 `--strict-approvals` 启动服务器后，高风险操作前会先在 Windows 对话框或控制台中询问你；文件写入和普通 Shell 命令仍然从不询问。格式化磁盘、用文件工具向 `C:\Windows` 写入、操作密码管理器，都始终拒绝。参见[哪些操作无需确认直接执行](../concepts/security-model.md#what-runs-without-asking)。

### 怎么让它停下来？

按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 或 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>，或者选择本地控制台中的**停止**，或托盘菜单中的**紧急停止**。这个桌面上每个使用 DeskUse 的应用都会停下，除状态查询外的所有操作都会被拒绝，直到你按下**恢复**。如果只想临时打断一下，就在它点击或输入时动一下鼠标：它会立即让出控制权，屏幕顶部的状态条上会出现**恢复**和**停止**。如果其他程序占用了这个快捷键，它就只在 AI 工作期间以及之后的一分钟内能让 AI 停下，所以请先测试一次。参见[保持掌控](../concepts/human-control.md)。

### AI 操作时我碰了鼠标会怎样？

AI 会让出鼠标和键盘，控制权归你。如果之后 10 秒内你什么都不做，控制权就会交还给 AI，并且会告诉模型先重新查看屏幕；屏幕顶部的状态条会显示倒计时。如果你在那之后不久再次打断，AI 就会一直等到你按**恢复**。这个时间可以用 `control_guard.resume_after_idle_sec` 修改，也可以关闭自动交还。AI 在后台做的事，在你使用鼠标时会继续进行。参见[人工让位](../concepts/human-control.md#human-yield)。

### AI 操作电脑时，我能继续做自己的事吗？

能，只要让 AI 在后台工作：它会操作你窗口后面的窗口，鼠标、键盘和焦点都留给你。请在提示词里说明“在后台”，并写出窗口的名称；或者在控制台的**设置**视图中开启**能在后台做就在后台做**。有些事仍然需要窗口在最前面，例如拖拽和右键点击。AI 在后台工作时，你的输入不会让它暂停，紧急停止会。参见[在后台工作](../guides/work-in-background.md)。

### 屏幕上的第二个指针是什么？

它是画出来的，用来显示 AI 在哪里操作。它属于实时浮层；浮层还包括发光的屏幕边缘、即将使用的控件四周的方框，以及说明正在发生什么的状态条。点击会穿过它；AI 收到的截图和录屏中都没有它。你可以在 `config.json` 中分别关闭各个部分。参见[实时浮层](../concepts/human-control.md#the-live-overlay)。

### 能让 AI 只看屏幕、什么都不碰吗？

能：在托盘菜单或控制台的**设置**视图中开启**只看不动**。之后 AI 可以查看屏幕，读取文件、文档和网页，也可以给你指出某样东西，但不会改动任何东西：不用鼠标，不用键盘，不动窗口，不启动程序，不运行命令，不写文件，也不操作浏览器。它立即生效，对这个桌面上每个使用 DeskUse 的应用都有效，并会结束仍在运行的命令。如果没有托盘图标，请在 `config.json` 的 `control_guard` 部分把 `look_only` 设为 `true`，然后重启使用 DeskUse 的应用。参见[只看不动](../concepts/human-control.md#look-only)。

### 哪些数据会发给 AI 服务商？

AI 观测到的一切都会发给你的 AI 客户端及其模型服务商：屏幕截图、屏幕上元素的名称、它所读取窗口中的文字、文件和文档内容，以及 Shell 输出。在此之前，服务器会涂黑密码管理器和密码框，并对文本中已知格式的密钥做脱敏，但屏幕上其他可见的内容都会以图片形式发送。服务器只在内存中保存观测结果；在 HTTP 模式下，它会为每个请求在日志文件中写一行，不含参数和结果。参见[哪些数据会离开你的电脑](../concepts/privacy.md)。

### AI 能看到我的密码吗？

能，只要密码显示在屏幕上某个服务器不做遮蔽的地方。密码管理器窗口和 Windows 凭据提示在每张截图中都会被涂黑；密码框在完整观测中会被涂黑，而且从不读取。每次操作后返回的截图也会遮蔽密码框，但操作刚结束时才出现的登录表单，仍可能在那一张图片里未经遮蔽地露出来；浏览器标签页中的密码库无法按程序名识别，以明文显示的密码会和其他像素一样被发送。不想被看到的内容请先关掉，输入密码时请使用接管。参见[哪些数据会离开你的电脑](../concepts/privacy.md#screenshots)。

## 运行要求

### 需要安装 Python、Node.js 或 uv 吗？

不需要。DeskUse 是原生 Windows 程序，不需要安装 Python、Node.js 或 .NET 运行时。内置的公网 HTTPS 地址会用到随包附带的第二个程序 `deskuse-tsfunnel.exe`，Shell 操作使用 Windows 自带的 PowerShell 和 cmd。参见[安装](../start/install.md#requirements)。

### Windows 10 能用吗？

Windows 10 尚未测试。DeskUse 在 Windows 11 上开发，程序不检查 Windows 版本，所以在 Windows 10 上可能可以启动。如果你试过，请告诉我们结果。参见[安装](../start/install.md#requirements)。

### 需要管理员权限吗？

不需要。它以普通用户身份运行，开机自启动只写入当前用户的注册表项。不建议以管理员身份运行，因为那样 AI 启动的一切也都会以管理员身份运行；`deskuse.exe doctor` 会显示 `elevated_admin`。参见[安装](../start/install.md#requirements)。

### 运行时 Windows 为什么弹出警告？

程序目前还没有代码签名，所以 SmartScreen 遇到它不认识的程序时，会显示“Windows 已保护你的电脑”（Windows protected your PC）。先用 `SHA256SUMS` 校验下载的文件，再依次选择“更多信息”（More info）和“仍要运行”（Run anyway）。如果开启了智能应用控制，它可能会直接阻止程序运行。参见[“Windows 已保护你的电脑”](./smartscreen.md)。

### 锁屏时还能用吗？

不能。截屏需要一个已解锁的交互式桌面，所以锁屏时观测会失败，报错 `Windows gave no picture of the screen (…)`。AI 工作期间，请让电脑保持开机、已登录并处于解锁状态；如果它在远程桌面客户端的窗口里工作，不要把那个窗口最小化。参见[故障排查](./troubleshooting.md#windows-gave-no-picture-of-the-screen-)。

## 功能与限制

### 能用我已登录的 Chrome 吗？

能，需要安装 DeskUse 扩展：这样 AI 就能在你日常使用的 Chrome 里、名为“DeskUse”的标签页组中读取页面、点击和填写表单，不占用你的鼠标和键盘。在你安装扩展之前，这项功能是关闭的，因为安装后 AI 就能操作你已登录的网站。参见 [Chrome 扩展](../guides/chrome-extension.md)。没有扩展时，AI 可以通过截图、鼠标和键盘操作任何 Chrome 窗口。第三种方式是你自己用远程调试端口启动 Chrome，它需要单独的配置文件，而且只能列出标签页、打开网址和读取页面文本。参见[通过调试端口使用 Chrome](../guides/chrome-cdp.md)。

### 能编辑我的 Excel 和 Word 文件吗？

它能读取 Excel、Word、PDF 和 CSV 文件，并新建 `.xlsx` 和 `.docx` 文件，但不能编辑已有文档；写入时如果用了已有文件的名字，会直接替换那个文件，不会询问。PDF 读取只提取文本，扫描页不做 OCR。要修改已有文档，可以让 AI 在真正的 Excel 或 Word 窗口里操作。参见[处理 Excel、Word、PDF 和 CSV 文件](../guides/office-documents.md)。

### 能重复做一项任务而不用重新摸索吗？

能，只要步骤相同：AI 可以用一个名称保存一串步骤，之后一次调用就能重新运行，并换上别的值，例如另一个月份。对它说“把这些步骤保存为配方”即可。你也可以在控制台的**配方**视图中自己运行，不需要 AI。配方按名称查找控件，所以程序改了界面上的名称之后，配方就会失效。参见[配方](../guides/recipes.md)。

### 支持哪些语言？

你可以用 AI 客户端支持的任何语言和它对话；服务器自己发给模型的消息是英文的。控制台、托盘菜单和审批对话框提供英文、简体中文和日文：服务器跟随 Windows 显示语言，遇到其他语言（包括繁体中文）时显示英文；也可以用 `--lang`、环境变量 `DESKUSE_LANG` 或 `deskuse.exe config --language <tag>` 指定其中一种。网页上也有语言切换。Windows OCR 只识别你的 Windows 用户已安装的语言；默认策略中的风险关键词覆盖英文、日文和中文，而旧版本创建的 `policy.yaml` 仍保留原来的关键词列表。参见[策略参考：语言](../reference/policy.md#languages)。

### 能在沙箱或虚拟机里运行吗？

能：在虚拟机里或单独的 Windows 账户下安装并运行整个服务器，再把 AI 客户端连到那个副本上；要获得真正的隔离边界，就该这样做。内置的隔离模式提供不了这样的边界：`vdesktop` 模式操作的是你正常的桌面，`sandbox` 和 `hyperv` 模式只把 GUI 操作发给你自己搭建的 Guest Agent（来宾代理），Shell 和文件操作仍在宿主机上进行。参见[在虚拟机或单独的 Windows 账户中运行](../guides/run-in-a-vm.md)和[隔离模式](../concepts/isolation-modes.md)。

## 更多帮助

如果这里没有你的问题，请查看[故障排查](./troubleshooting.md)、[已知限制](./known-limitations.md)或[获取帮助与反馈问题](./support.md)。所有帮助页面：[帮助概览](./index.md)。
