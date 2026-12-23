---
title: "已知限制"
description: "DeskUse 的已知限制：哪些还没实现、哪些有条件才能用，包括隔离、同一桌面上的多个 AI 应用、未签名程序、OCR 语言等。"
sidebar:
  order: 40
---

DeskUse 2.2.0 确实存在不足：审批提示默认关闭，隔离模式能力有限，程序没有做代码签名，也没有任何 AI 客户端做过端到端测试。本页列出尚未实现的功能、有条件才能用的功能、实际行为与描述不符之处、安全方面的限制，以及尚未测试的部分。

本列表描述的是 2.2.0 版。每一项都链接到有详细说明的页面。如果你遇到了这里没有列出的不足，请[报告给我们](./support.md)。

## 尚未实现

**隔离模式。** 只有 `host` 是完整的。`vdesktop` 只是换了个名字的 host 驱动：它在你平常的桌面上操作，不会创建独立的桌面。`sandbox` 和 `hyperv` 会把图形界面操作发给一个 Guest Agent（来宾代理），而这个代理需要你自己安装、启动并保证能连通；程序不会创建或配置任何虚拟机或 Windows 沙盒，发到那边的也只有图形界面操作。`read`、`zoom`、`point` 和剪贴板上的文件在这两种模式下不可用，[实时浮层](../concepts/human-control.md#the-live-overlay)不显示那边发生的事，而 DeskUse 2.1.1 或更早版本的 Guest Agent 在更新之前会拒绝 `move`、`modifiers`、`hold_ms`、`repeat` 和 `via`。Shell、文件、文档和浏览器操作始终在服务器所在的电脑上执行。在审批提示关闭时，模型还可以用 `switch_mode` 自己切换隔离模式；除非你配置了 Guest Agent，否则切换到 `sandbox` 或 `hyperv` 会被拒绝。见[隔离模式](../concepts/isolation-modes.md)和[在虚拟机中运行](../guides/run-in-a-vm.md)。

**按客户端区分的权限。** OAuth scope 会被声明和保存，但从不检查，所以任何有效的访问令牌都能调用所有操作。见[远程认证](../concepts/remote-auth.md#what-is-not-guaranteed)。

**列出或撤销已配对客户端的界面。** 要切断所有远程客户端，请停止服务器，删除数据目录中的 `oauth\store.json`，再重新启动。见[撤销访问权限](../concepts/remote-auth.md#revoke-access)。

**日志文件。** 服务器的日志输出到标准错误，操作日志只在内存中保留最近 300 条。唯一写入磁盘的是数据目录中的 `logs\mcp-http.log`（HTTP 模式）：发往 MCP 和 OAuth 端点的每个请求一行，有 JSON-RPC 方法和工具动作，没有参数和结果，所以看不出 AI 具体做了什么。

**审批对话框中的截图。** Windows 对话框会说明将要做什么、在哪个窗口中、DeskUse 为什么询问，以及模型自己给出的理由，但没有目标的图片。控制台会在 AI 最近截取的画面上标出位置，这张画面可能比屏幕上的内容旧。对于输入操作，询问中给出字符数、输入框以及最后是否按 Enter，不显示文字内容；文本中间的换行也会按下 Enter，而且不会显示出来。见[严格审批模式](../guides/strict-approvals.md#limits)。

**MCP 资源、提示词模板和服务器主动推送的事件流。** 服务器只提供工具；`GET /mcp` 返回 `405`。见 [HTTP 端点](../reference/http-api.md)。

**部分设置项。** `config.json` 和 `policy.yaml` 中有几个键会被读取，但不起作用，例如 `server.allowed_origins`。见[会被读取但未使用的键](../reference/config.md#keys-that-are-read-but-not-used)。

**更多界面语言。** 控制台、托盘和审批对话框提供英文、简体中文和日文；Windows 显示语言为其他任何语言（包括繁体中文）时，一律显示英文。发给模型的消息始终是英文。

**安装程序和包管理器。** 没有安装程序，winget、Scoop、Chocolatey、crates.io 和 MCP Registry 上也都还没有收录；其中几种渠道所需的发布文件已经准备好，但还没有提交。见[安装](../start/install.md#package-managers)。

## 有条件才能用

**已解锁的桌面。** 屏幕锁定时、窗口已关闭或最小化的远程会话中，以及在没有桌面的会话中，截屏和输入都会失败。见[故障排查](./troubleshooting.md#windows-gave-no-picture-of-the-screen-)。

**以管理员身份运行的程序。** 这样的窗口在最前面时，Windows 会丢弃没有管理员权限的程序发出的所有鼠标和键盘输入。操作以 `INPUT_BLOCKED` 失败；查看，以及在后台操作其他窗口，仍然可用。如果 10 秒内没有人使用电脑，指定了其他窗口（`target_window`）的操作会把那个窗口带到最前面再执行。这类程序自己的窗口则无法操作，除非 DeskUse 也以管理员身份运行。见 [`INPUT_BLOCKED`](./troubleshooting.md#input_blocked-)。

**在后台工作。** 使用 `background: true` 时，AI 操作的是你窗口后面的窗口，但不是什么事都能这样做。移动指针、拖拽、右键点击及其打开的上下文菜单、长按、按住按键时的点击和滚轮、在用 WPF 制作的程序中双击，以及在用 Tk 制作的程序中的任何点击，都需要窗口在最前面；这样的调用会以 `NOT_SUPPORTED` 被拒绝。由 Windows 为传统程序绘制的菜单在后台无法打开，但可以用 `menu` 选择其中的菜单项。浏览器以及基于浏览器的应用被其他窗口完全遮住时会停止绘制：点击和输入仍然会执行，但图片和文字可能是旧的，滚轮也不起作用。只要窗口露出窄窄一条就够了。如果你在用某个浏览器的一个窗口，而 AI 在它的另一个窗口中输入，那个窗口会短暂来到最前面。如果一个页面在 DeskUse 查看时从未显示过，在它露出之前不会提供任何按钮和输入框的信息。如果某个程序自己跳到最前面，而你恰好在那一刻自己切换到了别的窗口，它就会留在最前面。见[哪些事做不到](../guides/work-in-background.md#what-it-cannot-do)。

**UI Automation。** 一次观测只读取前台窗口或目标窗口，以及浮在它上面的内容：最多 120 个元素，限时 2.5 秒。`find` 最多查看一个窗口中的 3,000 个控件。只绘制像素的程序（例如游戏和一些自绘界面的应用）没有控件。它们的文字需要 OCR，而 OCR 只给出文字的位置。见[截图与屏幕识别](../concepts/observation.md#3-the-ui-automation-tree)。

**菜单。** 使用 `menu`，一次调用就能选中菜单项。如果程序的菜单是它自己绘制的，就要为此逐层打开并点击菜单，`find` 也只能看到已经打开的部分。见[菜单项](../reference/tools.md#entries-of-menus)。

**按名称查找控件。** `find` 需要一个名称。只显示图标、又没有向 UI Automation 提供名称或工具提示的按钮无法用名称指定；模型只能用编号或位置。名称按屏幕上的写法比对，所以模型必须使用程序界面的语言。有几个控件同样匹配时，不会点击任何东西，模型必须说明是哪一个。见[用名称指定控件](../concepts/observation.md#naming-a-control-instead)。

**日期和时间。** 只有能确定哪个数字是日时，`type` 才会填写日期字段。两位数的年份、数字之间用点分隔的时间、周（`<input type="week">`），以及不说明自己显示什么的字段都会被拒绝，字段内容保持原样。这时模型可以点击字段中的某一部分，再用方向键调整。见 [`desktop_type`](../reference/tools.md#desktop_type)。

**只存在于像素中的文字。** `read` 会用几种方式向程序获取文字。只剩下像素可用时，它返回的是看得见的内容，不包括滚动到可见范围之外的部分，而且可能认错字。见[读取文字](../concepts/observation.md#reading-text-and-enlarging-details)。

**等待画面稳定。** 正在操作的程序里如果有视频或动画，画面永远不会稳定下来。服务器能识别这种情况，最多 0.9 秒后就继续，所以图片可能是中间状态；这时返回结果中会有 `still_changing`。如果程序过一会儿才显示结果，其间看起来又不忙，也可能错过：模型应当[等待](../concepts/observation.md#the-screenshot-after-each-action)它预期出现的东西。

**等待某样东西消失。** 只有能查看整个窗口时，才能认定一段文字已经消失。如果程序没有响应，或者读不出它的文字，等待会以 `TIMEOUT` 结束。从未出现过的东西也算作已经消失：最后一次操作过去 2.5 秒后，等待就会结束，返回结果中会有 `"seen": false`。

**配方。** 配方只是重复步骤，并不理解它们。它按名称查找控件，所以界面上的名称变了，或者程序换了语言，配方就会失效。带有编号、坐标或窗口句柄的步骤，以及 Chrome 页面中的步骤，都无法保存。见[配方](../guides/recipes.md#limits)。

**OCR 语言。** Windows OCR 只能识别你的 Windows 用户已安装的语言。扫描版 PDF 无法读取：PDF 只做文本提取。见[离线 OCR](../concepts/observation.md#4-offline-ocr)。

**你已登录的 Chrome。** 通过调试端口的 Chrome 相关操作（`browser_*`）需要你自己带远程调试端口启动的 Chrome，而从 Chrome 136 起，这个端口只对单独的 `--user-data-dir` 配置文件有效，不能用你日常使用的那个。所以用这种方式时，“使用我已登录的 Chrome”实际上指的是你为 AI 另外登录的第二个配置文件。点击和填写表单走的是普通的屏幕操作，不经过调试端口。见[通过调试端口使用 Chrome](../guides/chrome-cdp.md)。Chrome 扩展（`chrome_*`，2.1.0 新增，默认关闭）则在你日常使用的 Chrome 里、“DeskUse”标签页组中的标签页上工作，但有它自己的限制，见 [Chrome 扩展](../guides/chrome-extension.md#limits)。

**紧急停止快捷键。** Windows 只把 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 分配给一个程序。由其中一个 DeskUse 持有它，并把停止转达给桌面上的其他所有 DeskUse。如果它被其他类型的程序占用，这个组合键只在 AI 工作期间（直到正在运行的命令结束）以及最后一次操作之后的一分钟内能让 AI 停下；控制台和启动横幅会说明这一点，DeskUse 每 5 秒重新向 Windows 申请一次。控制台和托盘中的按钮始终有效。你也可以在 AI 点击或输入时动一下鼠标，然后按状态条里的**停止**。用 `--no-guards` 启动的服务器没有快捷键，也不会被快捷键或其他服务器的托盘、控制台停下。仍在运行的 2.1.1 或更早版本的服务器（例如更新之后还没有重启的 AI 客户端启动的）同样不会被停下。见[紧急停止](../concepts/human-control.md#emergency-stop)。

**同一桌面上的多个 AI 应用。** 每个通过 stdio 使用 DeskUse 的应用都会启动自己的服务器，它们共用一套鼠标和键盘。同一时间只有其中一个使用鼠标、键盘、窗口或剪贴板。其他的要等待，最多 45 秒；之后调用以 `TIMEOUT` 失败，什么都不会执行。较长的批量调用，或者没有人答复的审批询问，都可能占用这么久。大多数带 `background: true` 的调用不需要排队。停止对每个 DeskUse 都有效，但**恢复**和关闭“只看不动”只对从同一个 `deskuse.exe` 文件运行的服务器有效：如果两个文件夹里各有一份，请在两边各做一次。没有接受这次**恢复**的服务器会为此显示自己的状态条。控制台中的**暂停**和托盘中的**暂停 AI** 只暂停这个服务器的客户端：其他应用的 AI 可以继续，也能看到屏幕。如果不希望其中任何一个看到屏幕，请使用紧急停止。见 [stdio 模式的限制](../clients/index.md#limits-of-stdio-mode)。

**你的输入引起的暂停。** 只有在 AI 正在点击、输入、按键、滚动、拖拽或移动指针时，你使用鼠标或键盘才会打断它。查看、Shell、文件和浏览器操作不会被打断，AI 在后台做的事也不会。默认情况下，你无输入满 10 秒后，AI 会自行继续；把 `control_guard.resume_after_idle_sec` 设为 `0`，暂停就只能按**恢复**结束。远程控制软件或辅助输入工具发送的输入不计入，除非你开启 `control_guard.count_remote_input`；开启之后，任何发送输入的程序都会打断 AI。见[人工让位](../concepts/human-control.md#human-yield)。

**实时浮层。** 它显示桌面上的操作，不显示 Shell、文件、文档或 `browser_*` 操作，所以屏幕上什么都没画时，也可能有任务正在运行。AI 操作期间，状态条上没有**停止**按钮，只写出快捷键。状态条里的**停止**只停下这个状态条所属的服务器。状态条里来自 AI 的消息是模型写的。见[实时浮层](../concepts/human-control.md#the-live-overlay)。

**只看不动。** 开启**只看不动**（`control_guard.look_only`）后，AI 不会改动任何东西，但仍然能看到屏幕，读取文件、文档和网页，而且读到的内容会发送给 AI 客户端。AI 之前打开的允许列表应用和网页会保持打开。用 `--no-guards` 启动的服务器，以及仍在运行的 2.1.1 或更早版本的服务器，收不到在其他服务器上开启“只看不动”的消息。见[只看不动](../concepts/human-control.md#look-only)。

**撤回调用。** 这需要客户端发送 `notifications/cancelled`。已经点击、输入或写入的内容不会撤销。见[撤回调用](../concepts/human-control.md#taking-a-call-back)。

**stdio 模式。** 没有控制台也没有托盘。加上 `--strict-approvals` 时，由 Windows 对话框询问；如果同时使用 `--no-native-dialog`，就没有地方可以答复，每个高风险操作都会在 60 秒后失败。恢复在状态条里进行：使用 `--no-guards` 或关闭了状态条时，暂停或接管之后必须由客户端重新启动服务器。见 [stdio 模式的限制](../clients/index.md#limits-of-stdio-mode)。

**Windows 审批对话框。** 它只能允许这一次或拒绝；10 分钟的临时许可只能在控制台中给出，所以 stdio 模式下没有。见[如何回应](../guides/strict-approvals.md#how-you-answer)。

**`deskuse connect`。** 它支持八种 AI 客户端。它不会改动带有注释的 JSON 文件。如果你指定的客户端里，名为 `deskuse` 的条目是一个远程地址或另一个程序，这个条目会被替换掉。见 [`connect`](../reference/cli.md#connect)。

**隧道。** 内置的公网地址需要 Tailscale 账号、一次性登录，并为你的 tailnet 启用 Funnel；使用 Cloudflare 隧道则需要 `cloudflared`。Tailscale Funnel 是测试版功能，有带宽限制；Cloudflare 快速隧道每次启动都会换一个新地址。见[远程访问](../guides/remote-access.md#limits)。

**登录时启动。** 开机自启动只登记开启它的那个副本的 `--config` 文件，不登记其他任何参数：`--strict-approvals`、`--tunnel`、`--port` 和 `--full-tools` 都不会带过去，所以请在 `config.json` 中设置这些选项。每个 Windows 用户只有一个启动项，所有副本共用。见[随 Windows 启动](../guides/autostart-and-tray.md#start-with-windows)。

**`allowed_roots`。** 它限制文件和文档工具可以写入的位置，但不限制读取、列出文件夹或 Shell 命令。见[限制文件工具可以写入的位置](../guides/customize-policy.md#limit-where-the-file-tools-may-write)。

**文档。** 写入功能只能新建简单的 `.xlsx` 和 `.docx` 文件，不能编辑已有文档，遇到同名的已有文件会直接替换，不会询问。读取 Word 时返回的是段落文本。读取功能会拒绝超过固定大小的文件（Word 和电子表格为 64 MiB，PDF 为 256 MiB，每个工作表 5,000,000 个单元格）。5,000,000 个单元格的上限只适用于 `.xlsx`、`.xlsm` 和 `.xlsb`：`.xls` 和 `.ods` 文件打开时会被完整解析，只受 64 MiB 文件大小上限的约束。解析器的缺陷如果引发 panic，只影响这一次调用的结果；栈溢出或内存耗尽则会结束服务器进程。见 [Excel、Word、PDF 和 CSV](../guides/office-documents.md#limits)。

**Shell 输出和网页。** 每个 Shell 会话只保留最后 512 KiB 的输出。`browser_scrape` 只是一个普通的 HTTP 请求，不执行 JavaScript，超时时间为 15 秒，一个网页最多只读取 8 MiB。见[工具参考](../reference/tools.md)。

## 实际行为与描述不符

以下几处，模型收到的说明文字或某个标签承诺的比代码实际做到的更多。

**`doctor` 的帮助文字。** 它把 UI Automation 列为检查项之一，但报告中并没有 UI Automation 相关的字段。见 [`doctor`](../reference/cli.md#doctor)。

## 安全方面的限制

完整的默认行为见[安全模型](../concepts/security-model.md)。以下是最容易被忽略的几点：

**审批默认关闭。** 在你用 `--strict-approvals` 启动服务器或设置 `"autonomous_mode": false` 之前，高风险（L3）操作都会无需确认直接执行。见[严格审批模式](../guides/strict-approvals.md)。

**暂停会自行结束。** 你的输入让 AI 暂停之后，只要你空闲满 10 秒，控制权就会交还给它，随后可能不经询问就执行高风险操作。如果要让 AI 等你，请用**暂停 AI** 接管，或者按**停止**。见[保持掌控](../concepts/human-control.md)。

**文件和文档的写入从不询问。** `fs_write`、`fs_edit`、`doc_excel_write` 和 `doc_word_write` 要么被策略允许（L2），要么被拒绝（L4）。即使加上 `--strict-approvals`，它们也不会弹出提示；不匹配任何高风险模式的 Shell 命令同样如此，例如运行脚本、`Copy-Item`、`Invoke-WebRequest` 或 `git push`。唯一的例外是决定 AI 客户端启动哪些程序的配置：在严格审批模式下，每次修改都会询问。见[哪些操作仍然无需确认直接执行](../guides/strict-approvals.md#what-still-runs-without-asking)。

**每次操作后的截图可能漏掉密码框。** 完整的观测会把密码框涂黑。点击、输入或其他输入类操作之后附带的截图也会遮蔽密码框，依据的是一次 UI Automation 查询，最多等待约 0.4 秒。响应更慢的窗口会按它上一次响应中找到的密码框来遮蔽，所以操作刚结束时才出现的登录表单，仍可能在那一张截图里未经遮蔽地露出来。滚动过的密码框会按它现在的位置遮蔽；而当一次密码框查询卡在某个停止响应的窗口上时，其他窗口如果没有记录过密码框，截图里这些窗口的密码框就不会被遮蔽。见[每次操作后的截图](../concepts/observation.md#the-screenshot-after-each-action)。

**终端从不算遮盖物。** 被另一个窗口盖住的敏感窗口不会被涂黑，因为它没有露出任何内容。终端可以设置成让后面的内容透出来，所以密码管理器位于终端后面时，会在那个终端上留下一块黑色区域；位于透明窗口或没有标题栏的窗口后面时也一样。如果 AI 必须在那里操作，请移开或关闭密码管理器。见[敏感窗口](../concepts/observation.md#2-sensitive-windows)。

**不检测像素中的个人数据。** 只有密码管理器等敏感窗口和密码框会被遮蔽。屏幕上能看到的其他内容都会以图片形式发给 AI 客户端。文本只针对少数几种密钥格式做脱敏。见[哪些数据会离开你的电脑](../concepts/privacy.md)。

**拒绝规则匹配的是文本。** 始终拒绝清单检查的是命令文本、程序名和窗口标题。模式没有覆盖到的命令、AI 先写成脚本再运行的内容，以及被启动的程序自己所做的任何事情，都不会被拦下。在 `cmd /c …` 或 `powershell -Command …` 里面，文本模式规则和删除规则仍然有效，但针对卷影副本、备份、`bcdedit /set` 和 Defender 设置的规则只检查每一段的第一条命令，所以 `cmd /c vssadmin delete shadows /all` 会作为普通的 L2 命令执行。某些管道或别名形式的删除命令，以及不带 `-Force`、对系统文件夹执行的 `Remove-Item -Recurse`，如果作为一整个带引号的字符串传给 `powershell -Command`（`powershell -Command "Remove-Item -Recurse C:\Users"`），会被判为高风险（L3），而不是被拒绝。见[始终拒绝只是模式过滤，不是沙箱](../concepts/security-model.md#always-denied-is-a-pattern-filter-not-a-sandbox)。

**密码框与快捷键。** 点击密码框会被拒绝，向调用指定的密码框或拥有键盘焦点的密码框输入也会被拒绝。快捷键不做这项检查，粘贴到拥有焦点的密码框中的内容也不受检查。无障碍树很粗略的 Chromium 页面，可能让探测发现不了密码框。见[哪些机制保护敏感内容](../concepts/security-model.md#what-protects-sensitive-things)。

**不可信内容标记。** 屏幕和网页上的文字（包括 Chrome 标签页列表）会被包在 `<UNTRUSTED_DESKTOP_OBSERVATION>` 标签里。这只是给模型的提示，并不是强制措施；错误消息会做脱敏，但不会被包起来（随 `AMBIGUOUS` 返回的控件列表会），文件、文档和 Shell 的结果也不会被标记为不可信内容，而且只有可选的 Gemini 技能会向模型解释这个标签。见[标记为不可信的内容](../concepts/privacy.md#content-marked-as-untrusted)。

**明文保存的密钥。** `config.json` 和 `oauth\store.json` 不加密地保存着所有密钥和令牌。任何以你的 Windows 用户身份运行的程序都能读取它们，能用本地 Bearer 令牌通过本机环回地址调用 `/mcp`，还能使用控制台的维护功能。见[威胁模型](../concepts/threat-model.md)。

**公网端点的细节。** 任何能访问到该地址的人都可以注册客户端（有频率限制）；`/health` 不需要令牌就会响应，并显示版本、状态和公网地址；MCP 和 OAuth 端点接受来自任意来源的跨域请求。见[哪些内容会暴露出去](../guides/remote-access.md#what-gets-exposed)。

**Guest Agent。** 它使用明文 HTTP 通信，只应用内置的默认策略，没有守护机制（紧急停止快捷键、因你的输入而暂停和实时浮层）。没有令牌时它会拒绝启动，但任何能访问它的端口、又持有这个令牌的人，都能在来宾系统里点击、输入和启动程序。见 [Guest Agent](../concepts/isolation-modes.md#the-guest-agent)。

**基于标题的保护。** 服务器通过标题前缀 `DeskUse · ` 来识别自己的控制台、登录页面、授权页面和错误页面、审批对话框，以及 HTTP 模式下显示启动输出的终端，通过程序名来识别密码管理器，所以浏览器标签页里的密码库识别不出来。标题里不再包含前缀 `DeskUse · ` 的窗口（用浏览器的“为窗口命名”改过名的窗口、会重命名标签页或改写分隔符的扩展程序、不理会页面“请勿翻译”要求的翻译工具）不会被识别为受保护窗口。其他任何标题中包含这个前缀的窗口，例如这样命名的文档，都会被当作受保护窗口。见[哪些机制保护敏感内容](../concepts/security-model.md#what-protects-sensitive-things)。

**严格审批模式与跟你作对的模型。** 启用 Shell 工具时，严格审批模式仍然不是一道隔离边界：识别输入控制命令和启动本服务器命令的规则匹配的是命令文本，所以改了名的程序副本、脚本文件，或者在运行时才拼出来的调用，都识别不出来；模型启动的程序仍然可以回应审批提示，或者操作受保护的窗口。关闭 Shell 工具（在 `config.json` 的 `system_tools` 下设置 `"enable_shell": false`）能缩小这个缺口，但不能把它堵上：文件、启动和图形界面工具仍然可以不经提示就创建并启动一个程序。“允许同类操作”仍然覆盖参数不同的同一条命令（例如对另一个路径执行的同一条删除命令）。见[严格审批模式](../guides/strict-approvals.md#limits)。

**风险关键词。** Enter 或 Space 按拥有键盘焦点的控件来评定风险，但在文本框里按 Enter 可能会触发一个默认按钮，而这个按钮的名称不会被检查；访问键，以及 UI Automation 没有描述的控件，都不会被评定。关键词只有英语、日语和中文三种，会被脱敏的身份证件号码也只有日本的个人编号（My Number）和中国居民身份证号。在其他语言的 Windows 上，用该语言标注的按钮不会触发风险关键词规则，即使加上 `--strict-approvals` 也一样。见[这张表没有说明的内容](../concepts/security-model.md#what-the-table-does-not-say)。

**托盘图标与控制台密钥。** 在服务器发送输入期间以及之后的 1.5 秒内，托盘会忽略双击、**打开控制台**、**恢复 AI 控制**和关闭**只看不动**，但其他进程直接投递给托盘窗口的窗口消息，仍然可以打开一个已登录的控制台；浏览器中控制台的批准和恢复按钮靠标题检查来保护，在同样的 1.5 秒内也会被拒绝，但 AI 启动的程序仍然可以在此之后按下它们；标签页打开期间，控制台密钥保存在浏览器的 `sessionStorage` 中。见[你应该知道的限制](../concepts/security-model.md#limits-you-should-know)。

**遮蔽覆盖不到的地方。** 实时缩略图（任务视图、Alt+Tab、任务栏预览）可能让受保护的窗口在截图中未经遮蔽地显示出来；敏感标签页的 URL 仍会被列出；不理会应用程序所设标题的终端不受保护。见[你应该知道的限制](../concepts/security-model.md#limits-you-should-know)。

**环回地址。** `browser_navigate` 会先解析主机名，把解析到环回地址的名称当作环回地址来评定风险，但 Chrome 会自己再解析一次，所以在两次解析之间换了解析结果的名称能混过去；没能及时解析的名称按它的文字来评定；`launch_app <url>` 仍然按写法来评定。见[你应该知道的限制](../concepts/security-model.md#limits-you-should-know)。

**其他不足。** `fs_list` 不做任何策略检查，可以列出任意文件夹，包括服务器受保护文件的名称和大小；指向这些文件的硬链接或自定义网络共享不会被识别；对普通文件中的密钥做脱敏只是显示过滤，不是访问控制；即使关闭了 Shell 工具组，`sys_list_processes` 仍会运行；隧道密钥通过命令行传给子进程；为服务器设置的 `TS_AUTHKEY` 等 Tailscale 环境变量也会传到边车程序。见[你应该知道的限制](../concepts/security-model.md#limits-you-should-know)。

## 尚未测试

**AI 客户端的端到端使用。** 每个客户端的配置都是依据厂商文档和服务器代码推导出来的；没有任何客户端留下过端到端测试记录。见[“未测试”是什么意思](../clients/index.md#what-untested-means)。

**Gemini 应用的整套流程。** 目前的记录还很短。2026 年 12 月，应用在一次轮换约 16 分钟后的刷新被拒，最可能是又发来了上一个刷新令牌；服务器现在会用新令牌对应答这种情况，改动之后的 6 天里 9 次刷新全部被接受。还有一个问题尚无定论：一份尚未证实的第三方报告称，Gemini 应用会丢弃工具结果中的图片块，那样模型就只能看到元素列表，看不到截图。此外，Google 只向年满 18 岁、身在美国、使用个人 Google 账号、开启了 History 且 Gemini 语言为英语的用户开放自定义应用。见[已知限制与待解决问题](../clients/gemini-app.md#known-limits-and-open-questions)。

**技能 ZIP。** 按照 Google 帮助页面的要求，ZIP 把 `SKILL.md` 放在根目录，但 Gemini 应用是否接受它，尚未测试。见 [ZIP 的目录结构](../guides/gemini-skill.md#the-zip-layout-untested)。

**Windows 版本。** 最低支持的 Windows 版本未知：程序不做检查，Windows 10 也未测试。见[安装](../start/install.md#requirements)。

**智能应用控制。** 尚未在全新安装的 Windows 11 上测试过智能应用控制会如何对待这些未签名的程序。见[智能应用控制](./smartscreen.md#smart-app-control)。

**缩放比例不同的多台显示器。** 混合 DPI 的环境尚未测试。见 [DPI 与多显示器](../concepts/observation.md#dpi-and-multiple-monitors)。

**性能。** 只在一台电脑上测过单个步骤；数字见[更新日志](https://github.com/huuufu/deskuse/blob/main/CHANGELOG.md)。没有其他电脑、远程桌面会话或完整任务的数据；完整任务的耗时主要取决于模型。`benchmark` 命令会输出在你自己电脑上的耗时。见 [`benchmark`](../reference/cli.md#benchmark)。

**其他未测试的场景。** 在 Chrome 136 及更高版本中配合单独配置文件使用 Chrome 相关操作；`sandbox` 和 `hyperv` 模式对接真实的虚拟机；已安装的 Tailscale 客户端的 Funnel 或 Cloudflare 隧道是否会添加那些让控制台无法经由隧道访问的转发请求头；以及在你自己的反向代理后面运行。见[通过调试端口使用 Chrome](../guides/chrome-cdp.md)、[隔离模式](../concepts/isolation-modes.md)、[哪些内容会暴露出去](../guides/remote-access.md#what-gets-exposed)和[你自己的反向代理](../guides/cloudflare-tunnel.md#your-own-reverse-proxy)。

## 发布与打包

**未签名的程序。** `deskuse.exe` 和 `deskuse-tsfunnel.exe` 没有做代码签名，所以 SmartScreen 会发出警告，智能应用控制可能会阻止它们运行。请用 `SHA256SUMS` 和构建证明（build attestation）校验下载的文件。见[“Windows 已保护你的电脑”](./smartscreen.md)。

**发布历史很短。** 首个版本 2.0.0 发布于 2026-12-07，2.1.0 发布于 2026-12-14，2.1.1 发布于 2026-12-15，2.2.0 发布于 2026-12-23，所以更新记录还很少。所有界面语言共用一个发布 zip，即 `DeskUse-v<version>-win64-universal.zip`；请从最新发布页下载，并用 `SHA256SUMS` 校验。见[校验下载的文件](../start/install.md#verify-the-download)。

相关页面：[故障排查](./troubleshooting.md) · [常见问题](./faq.md) · [安全模型](../concepts/security-model.md) · [帮助概览](./index.md)
