---
title: "安全模型：AI 无需确认就能做哪些事"
description: "让 AI 操作电脑安全吗？用表格列出 DeskUse 的默认行为：哪些操作无需确认直接执行，哪些在严格审批模式下需要审批，哪些始终拒绝，以及限制。"
sidebar:
  label: "安全模型"
  order: 40
---

默认情况下，DeskUse 让 AI 在你的电脑上做任何事都不会先问你，因为在你用 `--strict-approvals` 启动服务器之前，审批提示一直是关闭的（`autonomous_mode: true`）；只有一小部分操作始终拒绝。

本页是这款 Windows MCP 服务器的 Computer Use（让 AI 操作电脑）安全模型：默认行为、策略级别，以及每项保护措施管到哪里为止。默认情况下，AI 客户端只看到一个统一工具 `deskuse`；本页中的 `fs_write`、`shell_start` 等名称是它的操作（加上 `--full-tools` 后，服务器会列出 41 个工具：`deskuse` 加上 40 个独立工具）。策略对两者一视同仁。

## 让 AI 控制我的电脑安全吗？

这取决于电脑上有什么，以及你允许它做什么。简单来说：

- 服务器会以启动它的那个 Windows 账户的权限，在你真实的电脑上执行真实的操作（屏幕、鼠标、键盘、Shell、文件）。
- 审批提示默认关闭。点击“付款”、向终端输入、运行 `Remove-Item` 这类高风险操作都会无需确认直接执行，除非你开启[严格审批模式](../guides/strict-approvals.md)。
- 本地策略始终拒绝一组固定的破坏性操作和篡改服务器自身的操作，在每张截图中涂黑密码管理器，并涂黑密码框，后者有下文所列的限制。它匹配的是文本模式、程序名称和窗口标题。它不是沙箱。

## 哪些操作无需确认直接执行

这张表对应 2.2.0 版的默认配置：全新的 `config.json` 和随附的 `policy.yaml`。每一行分别说明默认情况下和加上 `--strict-approvals` 时会发生什么。

| AI 做什么 | 默认 | 加上 `--strict-approvals` |
| --- | --- | --- |
| 截图、查找控件、读取窗口中的文字、放大屏幕的一部分、等待、列出窗口、读取剪贴板 | 直接执行 | 直接执行 |
| 读取、列出和搜索文件；读取 Excel、Word、PDF 和 CSV 文件 | 直接执行 | 直接执行 |
| 在普通窗口中点击、输入、滚动、按键、移动指针，以及排列窗口（关闭窗口除外） | 直接执行 | 直接执行 |
| 运行批量步骤或配方 | 每一步单独评级 | 每一步单独评级，需要时询问 |
| 打开允许列表中的应用（记事本、画图、计算器、资源管理器、Chrome、Edge、Firefox、VS Code、Word、Excel、PowerPoint）且不带有风险的参数，或者打开 `http`/`https` 地址 | 直接执行 | 直接执行 |
| 在受保护文件夹之外新建、覆盖或编辑文件（`fs_write`、`fs_edit`、新的 `.xlsx` 和 `.docx` 文件） | 直接执行 | **直接执行：从不询问** |
| 运行不匹配任何高风险模式的 Shell 命令：运行脚本、`Copy-Item`、`Invoke-WebRequest`、`git push`，以及下面没有列出的其他任何命令 | 直接执行 | **直接执行：从不询问** |
| 拖拽（拖入或拖出终端或管理工具除外）、把文本或文件写入剪贴板、结束 Shell 会话、在你用调试端口启动的 Chrome 中加载不是环回地址的 `http`/`https` 页面 | 直接执行 | 直接执行 |
| 在终端或管理工具中点击或输入：命令提示符、PowerShell、Windows 终端、注册表编辑器、MMC、任务管理器 | **无需确认直接执行** | 询问你 |
| 点击名称或自动化 ID 匹配风险关键词的控件：Pay、Checkout、Transfer、Delete、Uninstall、Send、Publish、Approve、Submit、Buy、Install 等，关键词覆盖英语、日语和中文；或者在这类控件拥有键盘焦点时按 Enter 或空格键 | **无需确认直接执行** | 询问你 |
| 在聊天或邮件应用（按程序名称识别）中按 Enter 或发送快捷键（Ctrl+Enter、Alt+S），或在其中使用 `press_enter` 输入（输入的文本中间的换行不由这条规则评级） | **无需确认直接执行** | 询问你 |
| 按 Alt+F4、Shift+Delete、Win+R、Win+X、Ctrl+Alt+Delete 或 Ctrl+Shift+Escape | **无需确认直接执行** | 询问你 |
| 关闭任何窗口 | **无需确认直接执行** | 询问你 |
| 启动不在允许列表中的应用；带命令的脚本解释器（cmd、PowerShell、Python、node 等）；脚本、安装程序或快捷方式文件；`http://127.0.0.1:3000` 这样的环回地址，或在调试用的 Chrome 中加载这样的地址；带可执行文件、脚本或环回地址参数的允许列表应用，或者带任何参数的资源管理器 | **无需确认直接执行** | 询问你 |
| 运行匹配高风险模式的 Shell 命令：删除、移动或覆盖（`rm`、`del`、`Remove-Item`、`Move-Item`、`Set-Content`、`Out-File` 等，以及 .NET 文件 API、`robocopy /MIR`、Python 和 Node 的删除调用、`git clean`），修改注册表或服务，`Stop-Process`、`taskkill`、`netsh`、`icacls`、`takeown`、`winget`/`choco uninstall`、`git push --force`、`git reset --hard`、`curl … \| sh`、`Invoke-Expression` | **无需确认直接执行** | 询问你 |
| 运行发送键盘或鼠标输入、或者操控其他窗口的 Shell 命令（`SendKeys`、`SendInput`、`user32`、`WScript.Shell`、UI Automation、GUI 自动化库、`wscript`、`cscript`、`mshta`）；用 `switch_mode` 更改隔离模式 | **无需确认直接执行** | 每次都询问你，没有“允许同类操作” |
| 操作敏感窗口：密码管理器，Windows 凭据、UAC 和登录提示，标题敏感的窗口，服务器自己的窗口 | 拒绝，并在截图中涂黑 | 拒绝 |
| 点击密码框，或向密码框输入：指调用通过元素或位置指向的那个密码框；调用未指定目标时，指当前拥有键盘焦点的控件 | 拒绝 | 拒绝 |
| 输入、粘贴、运行或启动匹配破坏性模式的文本：格式化磁盘、`diskpart`、磁盘相关 cmdlet、`cipher /w`、删除 HKLM 或 HKCR 注册表项、修改启动设置、删除卷影副本或备份、添加用户或管理员、关机或重启、关闭 Defender 实时监控；递归删除驱动器根目录本身（`C:\`、`D:\` 等；该驱动器上的文件夹不在此列），或者递归删除 `C:\Windows`、`C:\Program Files`、`C:\Users`、`C:\Boot`、`C:\Recovery`、你的用户目录（`~`、`$HOME`、`%USERPROFILE%`）或这些位置之一中的路径，前提是路径以上述形式之一写出（指向那里的相对路径不匹配）；对文本中含有 `C:\`、`Users` 或 `Windows` 的任何路径执行 `Remove-Item`（同时带 `-Recurse` 和 `-Force`）或 `rd /s` | 拒绝 | 拒绝 |
| 打开不带命令的交互式 Shell 或解释器（`cmd`、`powershell`、`python`、`node`、`bash`、`wsl`） | 拒绝 | 拒绝 |
| 用文件工具向 `C:\Windows`、`C:\Program Files`、`C:\Program Files (x86)`、`C:\ProgramData\Microsoft\Windows`、`C:\Boot` 或 `C:\Recovery` 下写入；设置了 `allowed_roots` 时，向其范围之外写入 | 拒绝 | 拒绝 |
| 修改服务器自己的 `policy.yaml`、`config.json`、OAuth 存储或 Tailscale 状态，或读取其中含有密钥的文件（文件工具检查解析后的路径；Shell 和启动操作检查命令文本）；打开本地控制台或它的 API；通过 Shell 或启动工具以服务器或 Guest Agent 身份启动本程序；在你没有配置 Guest Agent 时切换到 `sandbox` 或 `hyperv` 模式 | 拒绝 | 拒绝 |
| 一分钟内超过 300 次经策略检查的操作 | 拒绝 | 拒绝 |

“询问你”是指在原生对话框或本地控制台中弹出提示。你有 60 秒时间答复，超时则拒绝该操作。stdio 模式下既没有对话框也没有控制台，所以“询问你”各行中的每个操作都会超时并被拒绝（参见 [stdio 模式的限制](../clients/index.md#limits-of-stdio-mode)）。

### 这张表没有说明的内容

- **拒绝只作用于被检查的那个工具。** 针对 `C:\Windows` 等文件夹的规则以及 `allowed_roots` 只适用于文件和文档工具。像 `Copy-Item tool.dll C:\Windows\System32\` 这样的 Shell 命令不匹配任何模式；策略把它评为 L2，能否成功只取决于 Windows 的文件权限。
- **同一条命令，写法不同，结果可能是拒绝，也可能是放行。** 参数顺序无关紧要：`Remove-Item C:\projects\old -Recurse -Force` 和 `Remove-Item -Recurse -Force C:\projects\old` 一样会被拒绝。但 `Remove-Item -Recurse C:\projects\old`（没有 `-Force`）、`Remove-Item D:\work\out -Force -Recurse` 和 `Remove-Item .\build -Recurse -Force` 不匹配任何拒绝规则。它们被评为 L3，所以默认情况下会无需确认直接执行。路径按写出来的样子读取，不做解析：如果 Shell 的工作目录是你的用户目录，`Remove-Item -Recurse -Force Documents` 同样不匹配任何拒绝规则。包在另一条命令里的命令只会被部分检查：`cmd /c vssadmin delete shadows /all` 和 `powershell -Command Set-MpPreference -DisableRealtimeMonitoring $true` 会被当作普通命令通过，因为针对卷影副本、备份、启动配置和 Defender 的规则只读取命令行中每一段的第一条命令。另外，`powershell -Command "Remove-Item -Recurse C:\Users"` 是一个不带 `-Force` 的带引号字符串，它被评为 L3，而不是被拒绝。
- **严格审批模式并不能拦住所有高风险的事。** 用 `fs_write` 覆盖文件、先写一个脚本再运行它、从 Shell 下载程序再启动它，这些都不在 L3 清单里，永远不会询问。
- **关键词清单很短。** “OK”“Confirm”“Yes”和“Next”都不匹配。“Submit”“Buy”“Remove”“Install”“Post”“Donate”和“Discard”单独出现时，只有位于简短名称的开头才会匹配（例如“Submit”“Install now”）；在句子中间，只有“buy now”或“submit payment”这类固定短语才会匹配。关键词清单来自 `policy.yaml`：由早期版本创建的文件会保留它自己的清单，其中没有这些英文词，而且只包含写出该文件的那个构建版本的语言。关键词只有英语、日语和中文：用其他语言标注的按钮永远不会匹配。检查读取的是控件的 UI Automation 名称和自动化 ID，所以不暴露名称的应用（画布应用、游戏、部分自绘界面）永远不会被标记。开启严格审批模式时，Enter 或空格键按拥有键盘焦点的控件评级，但只看这一个控件：在文本框中按 Enter 可能会提交一个默认按钮，而这个按钮的标签不会被检查；访问键和 UI Automation 没有描述的控件不会被评级。
- **严格审批模式不是防范模型的边界。** 在 Shell 工具开启的情况下，严格审批模式仍然不是一道能把模型限制住的边界。发送输入的 Shell 命令和以服务器身份启动本程序的命令都是按文本识别的，所以改了名的程序副本、脚本文件或运行时才拼出来的调用都不会被识别；而且模型启动的程序仍然可以回答审批提示，或者操作受保护的窗口。严格审批模式防的是失误，以及听从你指示的模型。关掉 Shell 工具（在 `config.json` 的 `system_tools` 下设置 `"enable_shell": false`）能去掉一条途径，但文件、启动和图形界面工具仍然可以不经提示就创建并启动程序；所以要防范与你作对的模型，请在虚拟机中运行服务器（[在虚拟机中运行](../guides/run-in-a-vm.md)）。
- **“允许同类操作”会覆盖带其他参数的同一条命令。** 控制台会完整显示最多 6,000 个字符的 Shell 命令；更长的命令只显示开头和结尾，并且不提供“允许同类操作”；Windows 对话框最多显示 900 个字符（更长的命令显示前 600 个和后 250 个字符）。对 Shell 命令给出的“10 分钟内允许同类操作”，会覆盖之后所有包含相同高风险命令的命令，无论参数是什么：同一个删除命令换一个路径，也会无需确认直接执行。
- **程序按可执行文件名匹配。** 在浏览器标签页中运行的密码管理器、聊天应用或邮件客户端，在策略看来就是 `chrome.exe` 或 `msedge.exe`。按程序名称的规则对它不起作用；只有恰好与窗口标题匹配的敏感标题模式才可能起作用。
- **密码框只能通过 UI Automation 识别。** 点击或输入时，检查的是调用指向的目标；对于不指定元素或位置的 `type` 调用，检查的是当前拥有键盘焦点的控件：如果无法检查这个控件（没有及时响应、UI Automation 返回错误，或者读不到密码标志），输入会被拒绝；但如果 UI Automation 回答说没有任何控件拥有焦点，文字就会不经检查直接输入。指向某个点或控件的 `type` 调用，在读不到那里的控件时会被拒绝；如果用来放置焦点的那次点击最后落进了密码框，也会被拒绝（标签“密码”会把焦点传给它的输入框）。在无障碍树比较粗略的 Chromium 页面上，这些探测可能发现不了密码框。快捷键不做检查：用 <kbd>Ctrl</kbd>+<kbd>V</kbd> 把剪贴板内容粘贴到拥有焦点的密码框，是普通的 L1 操作。在 `sandbox` 和 `hyperv` 模式下，不检查拥有焦点的控件。
- **“敏感窗口”覆盖宿主机桌面上的输入、观测和窗口管理。** 点击、输入、快捷键、滚动、拖拽、把指针移到那里、`focus_window` 操作、除 `unlock_target` 以外的所有 `window_control` 操作、直接观测，以及在其中使用 `find` 和 `read`，都会被拒绝；`zoom` 会把它们涂黑。在 `sandbox` 和 `hyperv` 模式下，宿主机没有窗口信息，这些窗口检查会被跳过（[隔离模式](./isolation-modes.md#checks-that-are-skipped-in-guest-modes)）。

具体规则、清单和匹配方式见[策略参考](../reference/policy.md)。

## 策略级别 L0 到 L4

服务器自己的策略引擎会在每个调用到达时为它评级。级别不由模型选择，模型发送的 `reason` 文字也不会改变判定结果。

| 级别 | 含义 | 例子 | 默认 | 加上 `--strict-approvals` |
| --- | --- | --- | --- | --- |
| L0 只读 | 读取 | 截图、列出窗口、读取文件 | 直接执行 | 直接执行 |
| L1 低风险 | 普通的图形界面操作 | 普通的点击和输入、启动允许列表中的应用 | 直接执行 | 直接执行 |
| L2 中风险 | 不在风险清单上的改动 | Shell 命令、在受保护文件夹之外写文件 | 直接执行 | 直接执行 |
| L3 高风险 | 风险清单上的操作 | 向终端输入、在聊天应用中按 Enter、点击“付款”或“删除”按钮、`Remove-Item`、`taskkill`、启动脚本解释器或不在允许列表中的应用 | **无需确认直接执行** | 等待人工审批；60 秒后拒绝 |
| L4 始终拒绝 | 拒绝清单上的操作 | `format C:`、`diskpart`、删除卷影副本、用文件工具写入 `C:\Windows` 或 `C:\Program Files`、触碰服务器自己的密钥 | 拒绝 | 拒绝 |

被拒绝的调用返回 `POLICY_DENIED`。在严格审批模式下，审批被拒绝返回 `APPROVAL_DENIED`，无人答复则返回 `APPROVAL_TIMEOUT`（参见[错误码](../reference/error-codes.md)）。

## “始终拒绝”是模式过滤器，不是沙箱

L4 规则有两个来源：

- **`policy.yaml` 中的清单：** `blocked_processes`、`sensitive_window_title_patterns`、`deny_text_patterns` 和 `protected_path_prefixes`。`blocked_processes`、`deny_text_patterns`、`protected_path_prefixes` 以及 L3 清单 `high_risk_shell_patterns` 和 `input_control_shell_patterns` 中随附的条目，每次加载文件时都会被重新加回，所以从文件里删掉它们不起作用。敏感标题模式不会被加回。每个清单你都可以添加条目。
- **编译进程序的规则：** 密码框、服务器自己的窗口、磁盘和卷命令、`diskpart`、`cipher /w:`、删除注册表配置单元、修改启动配置、删除卷影副本和备份、创建用户和管理员、关机和重启、关闭 Defender 监控、灾难性的递归删除、不带命令的交互式 Shell、以服务器或 Guest Agent 身份启动本程序，以及任何涉及服务器自身文件或本地控制台的内容。这些规则无法修改。

在匹配之前，引擎还会把命令去掉 PowerShell 反引号和 cmd 脱字符后再检查一次，并解码 PowerShell `-EncodedCommand` 的载荷；两个 L3 Shell 清单也会与这些形式进行匹配。格式错误或嵌套的编码命令会被拒绝。针对递归删除、`format`、`net user`、`net localgroup`、`reg delete`、`cipher` 和 `rm` 的规则，无论参数顺序如何，都能匹配到它们的开关和目标。

这些仍然只是针对文本的检查。它们拦不住：

- 模式不认识的命令，或者模式认识、但写法出乎模式预期的命令（别名、管道、相对路径，或者包在 `cmd /c` 或 `powershell -Command` 里的篡改命令）；
- AI 先写入文件（L2）、再运行（L2）的脚本；
- AI 启动的程序在启动之后做的任何事。

凡是没有被拒绝的操作，都以运行服务器的账户的全部权限执行；如果你以提升的权限启动了服务器，那就是管理员权限。Shell 会话和有风险的启动进程被放进 Windows 作业对象，只是为了在紧急停止时能把它们一起结束。这里的作业对象不设任何 CPU、内存、网络或文件限制。代码位于 `crates/winuse-security/src/policy.rs`；作业处理位于 `crates/winuse-sys/src/shell.rs`。

## 敏感内容靠什么保护

- **敏感窗口。** 1Password、Bitwarden、KeePass、KeePassXC、Enpass、LastPass 和 Dashlane 的窗口，Windows 凭据、UAC 和登录提示，标题匹配敏感模式的窗口（password manager、recovery phrase、seed phrase、private key 之类），以及服务器自己的窗口，只要能看见，就会在截图中被涂黑，时机是在图像发出之前、OCR 运行之前。确定被普通窗口盖住的部分不需要涂黑（[确切规则](./observation.md#2-sensitive-windows)）。它们的界面元素会被丢弃，它们的标题在窗口列表和错误信息中会被替换为 `[REDACTED_SENSITIVE_WINDOW]`；`target_window` 只能按程序名找到它们，`wait` 永远不会匹配它们。每次截图之前和之后都会查找窗口，在此期间移动过的窗口，两个位置都会被遮蔽。
- **密码框。** 通过 UI Automation 发现的密码框会被涂黑，并报告为不带值的 `[PASSWORD_FIELD]`。只有正在读取的那个窗口（目标窗口或前台窗口）中的密码框才会被发现。每次操作后附带的截图，只有在 UI Automation 及时响应，或者不久前在该窗口中见过这些密码框时，才会遮蔽它们（[详情](./observation.md#the-screenshot-after-each-action)）。
- **文本脱敏。** 发送给模型的文本（界面元素名称、`find` 和 `read` 返回的文字、文件和文档内容、Shell 输出、剪贴板、网页、Chrome 标签页标题和地址）会清除私钥、常见的 API 密钥格式、银行卡号和两种身份证件号码格式（日本的个人编号 My Number 和中国居民身份证号），以及服务器自己的密钥和令牌。
- **服务器自己的文件和控制台。** 文件工具无法写入策略或配置，也无法读取 `config.json`（以及保存它时写入的副本 `config.json.tmp`）、OAuth 存储或 Tailscale 状态；`fs_search` 会在打开这些文件之前就跳过它们。`fs_list` 仍会显示它们的名称和大小。启动和浏览器工具会拒绝控制台 URL，提到它的 Shell 命令会被拒绝（这是文本检查）。控制台、登录、授权、错误和审批窗口，以及 HTTP 模式下服务器输出启动信息的那个终端，都通过标题识别，并被当作敏感窗口处理。服务器发送输入期间及此后 1.5 秒内，托盘图标会忽略双击、“打开控制台”和“恢复 AI 控制”，状态条会忽略**恢复**，除非此后有物理输入。

以上各项都不取决于界面语言。随附的 `policy.yaml` 同时包含两种身份证件号码规则，以及英语、日语和中文的敏感标题。服务器自己的窗口按标题前缀 `DeskUse · ` 识别（它们的标题都以这个前缀开头，后面接什么都一样），也按改名为 DeskUse 之前的副本所用的标题（`Gemini WinUse · `、后面带一个空格的 `Gemini WinUse RS `、`Gemini WinUse RS OAuth` 和 `Gemini WinUse OAuth`）识别；标题中含有其中任何一个的其他窗口，也会被同样对待。这些页面会要求浏览器不要翻译它们。标题中不再含有这个前缀的窗口（用浏览器的“为窗口命名”改过名的窗口、会重命名标签页或改写分隔符的扩展程序、不理会页面“请勿翻译”要求的翻译工具）会失去这项保护。

没有任何机制会扫描截图像素中的个人数据。普通窗口中能看到的一切，都会以图片形式发给你的 AI 客户端。详情：[哪些数据会离开你的电脑](./privacy.md)。

## 让你保持掌控的机制

- **紧急停止：** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 或 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>，或者状态条、控制台、托盘中的按钮。除 `desktop_status` 以外的所有工具都会被拒绝，直到你恢复 AI 控制。如果另一个程序占用了这些快捷键，就只有按钮有效。
- **你的输入引起的暂停：** AI 执行输入操作期间，你在物理鼠标或键盘上的输入会结束这个操作，并让 AI 暂停。无输入 10 秒后，或者你按下**恢复**后，控制权交还给 AI；如果你再次打断，就只有**恢复**能结束暂停。你刚刚输入之后，AI 的下一个输入操作会等你。
- **人工接管：** 你操作时，可以从控制台或托盘暂停 AI；AI 也可以通过 `request_human` 把控制权交给你。它从不自行结束。
- **只看不动：** `control_guard.look_only` 让 AI 可以看到桌面，但不能操作。
- **实时浮层：** 第二个指针、发光的屏幕边缘和状态条会显示 AI 在做什么，以及控制权在谁手里。
- **撤回调用：** 客户端可以结束正在运行的操作；按键和鼠标按钮会被松开。

每一项如何工作、在哪些情况下会失效：[保持掌控](./human-control.md)。

## 一段话说清远程访问

stdio 模式下，服务器不开放任何网络端口。HTTP 模式下，它监听 `127.0.0.1:18765`；在默认的隧道模式 `auto` 下，它可以通过 Tailscale Funnel 或 Cloudflare 隧道把这个端口发布到互联网上（Tailscale 的方式需要你先登录并启用 Funnel）。通过隧道访问时：`/mcp` 需要 OAuth 访问令牌；客户端只有在你输入电脑上显示的 6 位配对码之后才能拿到令牌；OAuth 端点和 `/health` 是公开的；本地控制台只响应来自这台电脑的直接请求。通过随附的 Tailscale 边车程序访问时，控制台返回 `403`；通过已安装的 Tailscale 客户端的 Funnel 或 Cloudflare 隧道访问时，它是否同样拒绝，取决于这些服务添加的请求头，目前未测试（[详情](../guides/remote-access.md#what-gets-exposed)）。OAuth 作用域（scope）不强制执行，所以任何有效令牌都能调用所有工具；令牌以未加密形式存放在数据目录中。如果客户端与服务器在同一台电脑上，请用 `--tunnel none` 启动。详情：[远程认证](./remote-auth.md)和[远程访问](../guides/remote-access.md)。

## 你应该知道的限制

- 在默认模式下，所有 L3 操作都无需确认直接执行。
- stdio 模式下无法应答审批提示。
- 提示中显示的是模型写的理由文字，不显示目标的截图。对于输入操作，只显示字符数和 `press_enter` 标志，不显示文字本身；文字中间的换行也会按下 Enter，而且不会显示出来。
- 10 分钟的临时许可（“10 分钟内允许同类操作”）会在紧急停止或人工接管时结束，恢复后也不会回来；人工让位不会结束它。紧急停止或人工接管发生时仍未答复的审批提示会被立即拒绝，恢复后仍然是拒绝；原生对话框会留在屏幕上，但它的答复会被忽略。
- 你的输入引起的暂停，会在无输入 10 秒后自行结束。如果 AI 只应在你同意后才继续，请把 `control_guard.resume_after_idle_sec` 设为 `0`。
- 远程控制软件和辅助输入工具的输入不会让 AI 暂停，除非你开启 `control_guard.count_remote_input`。
- “只看不动”只管桌面。Shell、文件、文档和浏览器操作仍会执行。
- [配方](../guides/recipes.md)是数据目录中的普通文件。AI 可以用文件工具读取和修改它们。配方运行时，每一步都会重新检查。
- `read` 会返回屏幕上看不到的文字，例如文档的其余部分，或终端之前的输出。
- 剪贴板上的文件可以粘贴到任何程序中，而 AI 把它们放到剪贴板之前不会有任何询问。
- 截图不会被扫描以查找个人数据；只有敏感窗口和密码框会被遮蔽，而操作后截图中的密码框，只有在 UI Automation 及时响应，或者服务器不久前在该窗口中见过它们时，才会被遮蔽。
- 风险关键词、敏感标题和身份证件号码规则只覆盖英语、日语和中文；早期版本留下的 `policy.yaml` 会保留它原来的清单。在其他语言的 Windows 上，用该语言标注的按钮不会触发风险关键词规则，即使使用 `--strict-approvals` 也是如此。聊天和邮件应用按一份固定的程序名称清单识别。
- 窗口保护基于程序名称和窗口标题。标题中不再含有前缀 `DeskUse · ` 的窗口（用浏览器的“为窗口命名”改过名的窗口、会重命名标签页或改写分隔符的扩展程序、不理会页面“请勿翻译”要求的翻译工具）不会被识别为受保护窗口。
- 双击托盘图标会打开一个已经登录的控制台。服务器发送输入期间及此后 1.5 秒内，托盘会忽略双击、“打开控制台”和“恢复 AI 控制”，除非此后有物理输入；但其他进程直接投递给托盘窗口的窗口消息，仍然可以打开一个已登录的控制台。浏览器中控制台的批准和恢复按钮受标题检查保护，服务器在同样的 1.5 秒内也会拒绝它们；但 AI 启动的程序仍然可以在此之后按下它们。标签页打开期间，控制台把会话密钥保存在浏览器的 `sessionStorage` 中，浏览器可能会把它存进自己的用户配置文件夹。
- 遮蔽和标题脱敏并不覆盖所有途径。实时缩略图（任务视图、Alt+Tab、任务栏预览）可能让受保护的窗口未经遮蔽地出现在截图中；标题敏感的标签页，其 URL 仍会被 Chrome 工具列出；如果终端不理会程序设置的标题、保留自己的标题，那么显示服务器启动输出（包括配对码）的那个终端就不受保护。在操作后的截图中，滚动过的密码框按它现在的位置遮蔽；而当某次密码查询卡在一个无响应的窗口上时，其他没有记住密码框的窗口返回的截图中，密码框不会被遮蔽。
- `browser_navigate` 会查询主机名，把解析到环回地址的名称当作环回地址评级，但 Chrome 会自己再解析一次，所以在这两次解析之间改变了解析结果的名称可以过关；1.5 秒内解析不出来的名称按文本评级，`example.com`、`example.net` 和 `example.org` 不做查询，而 `launch_app` 打开地址时仍然按文本评级。`browser_scrape` 在连接时会拒绝解析到环回地址的名称。
- Shell 规则匹配的是文本；子进程以你的权限运行，不在沙箱中。
- `allowed_roots` 只限制文件工具的写入。`fs_list` 没有策略检查，可以列出任何文件夹，包括服务器受保护文件的名称和大小。受保护的文件按路径识别：通过硬链接或自定义网络共享以另一个路径暴露出来的这些文件，不会被识别。对普通文件中的密钥做脱敏只是显示过滤，不是访问控制。即使 `enable_shell` 关闭，`sys_list_processes` 仍然可用。
- 密钥和令牌以明文存放在 `config.json` 和 `oauth\store.json` 中。任何以你的用户身份运行的程序都能读取它们，能用本地 Bearer 令牌在环回地址上调用 `/mcp` 并获得全部工具权限，能读取操作日志和最近 24 张截图，还能使用控制台的维护 API（紧急停止、更换配对码、开机自启动、重启隧道）。
- 通过隧道访问时，`/health` 是公开的，会显示版本、状态和公网 URL。MCP 和 OAuth 端点会响应来自任何来源的跨域请求。
- 屏幕文字用 `<UNTRUSTED_DESKTOP_OBSERVATION>` 标签包裹，其中看起来像这个标签的文字会被无害化处理。这个标签只是给模型的提示，不是强制措施。错误信息会脱敏但不会被包裹（随 `AMBIGUOUS` 返回的控件列表会被包裹），文件、文档和 Shell 的结果也不会被标记为不可信内容。
- 当前台窗口是标题包含“gemini”“google ai studio”“claude”或“chatgpt”的浏览器窗口，并且未指定目标时，键盘输入会被拒绝。任何带这类标题的标签页都会触发这条规则。
- 快捷键可能注册失败。浮层会显示 AI 在做什么；它不是检查，Shell 和文件操作也不会出现在其中。
- `vdesktop`、`sandbox` 和 `hyperv` 隔离模式不隔离 Shell、文件、文档或浏览器工具（参见[隔离模式](./isolation-modes.md)）。Guest Agent（来宾代理）使用明文 HTTP，并且只使用内置策略。`switch_mode` 是 L3 操作：审批关闭时它会无需确认直接执行；除非你配置了 Guest Agent，否则切换到 `sandbox` 或 `hyperv` 会被拒绝。在 `sandbox` 和 `hyperv` 模式下，图形界面操作会跳过宿主机端的窗口检查（敏感窗口、服务器自己的窗口、焦点和位置检查）。
- 为服务器设置的 `TS_AUTHKEY` 等 Tailscale 环境变量会被隧道边车程序继承。
- 发布的程序没有做代码签名（参见 [SmartScreen 警告](../help/smartscreen.md)）。

完整的缺口清单（包括未测试的部分）见[已知限制](../help/known-limitations.md)。谁可能滥用服务器、会怎样滥用，请阅读[威胁模型](./threat-model.md)。

## 推荐配置

1. 用标准（非管理员）Windows 账户运行服务器，并且只在使用时运行。如果需要真正的边界，请使用虚拟机或单独的账户：[在虚拟机中运行](../guides/run-in-a-vm.md)。
2. 在摸清你的模型和客户端会怎样表现之前，先用 `--strict-approvals` 启动，并使用 HTTP 模式的客户端，这样你才能应答提示。如果只想让模型观看，请设置 `control_guard.look_only`。
3. 除非 Gemini 应用这类云端客户端需要公网地址，否则使用 `--tunnel none`。
4. 在 AI 观测屏幕之前，关掉密码管理器、网上银行页面和私人文档。
5. 不要公开数据目录（`%LOCALAPPDATA%\DeskUse`，或你的 `--config` 文件所在的文件夹）。不要同步它，也不要把它附到 issue 里。
6. 记住 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>，并在依赖它之前，先确认它在你的电脑上有效。

如需报告漏洞，请使用 [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md) 中说明的私密表单。关于服务器如何工作的更多内容：[核心概念概览](./index.md)。
