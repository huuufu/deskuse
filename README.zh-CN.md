<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>让 Gemini、Claude、ChatGPT 或任意 MCP 客户端操控你的 Windows 电脑，并在屏幕上看到它在做什么。</b><br>
  Google 官方 Gemini Computer Use 目前仅支持 Mac。DeskUse 把 Windows 上的 Computer Use（让 AI 操作电脑）带到 Gemini 应用（网页和手机）、claude.ai、ChatGPT、Claude Code、Cursor 和 Codex。单个原生 Rust <code>.exe</code>，无需 Python 或 Node.js。
</p>

<p align="center">
  <b>状态：</b>本机 stdio 与 HTTP/OAuth 核心全链路已于 2026-12-07 在 Windows 11 上实测通过；各第三方客户端配置片段依据厂商文档整理。程序尚未做代码签名。<br>
  独立的开源项目，与 Google 无关联，非官方项目。
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>简体中文</b> · <a href="README.zh-TW.md">繁體中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <img src="assets/readme/demo-zh-CN.webp" width="830" alt="动画：带琥珀色光晕的指针飞到搜索框并输入，导出找到的两张发票；有人移动鼠标时它停手，点“恢复”后继续，并指出其中一张发票。">
  <br><sub><b>AI 工作时你看到的画面。</b>它找到输入框、输入、导出结果；你一碰鼠标它就停手；你点“恢复”，或者停止操作十秒后，它再继续。画面由 DeskUse 自己的浮层代码绘制，应用是示例。</sub>
</p>

<p align="center">
  <a href="#快速开始">快速开始</a> ·
  <a href="#连接-ai-客户端">客户端</a> ·
  <a href="#安全">安全</a> ·
  <a href="#工作原理">工作原理</a> ·
  <a href="#和其他方案相比">对比</a> ·
  <a href="#常见问题">常见问题</a> ·
  <a href="https://huuufu.github.io/deskuse/zh-cn/">文档</a>
</p>

## DeskUse 是什么？

DeskUse 是开源的 **Windows Computer Use MCP 服务器**：云端 AI 应用（**Gemini 应用**、**claude.ai**、**ChatGPT**）通过 HTTPS 连接它，本机的编程智能体（**Claude Code**、**Cursor**、**Codex**、**VS Code**）通过 stdio 连接它。

- **按名称指定控件，不用在截图里找。** AI 只需发出 `click` 并带上 `find: "Save"`。如果有几个控件同样匹配，它拿到的是一份列表，不会靠猜。
- **画面静止后才给图片。** 操作在屏幕不再变化之后返回一张截图，并说明点中了什么、什么发生了变化。
- **AI 在做什么，你看得见。** 它有自己的指针，带一圈柔光和“正在操控鼠标指针”字样。目标会被框出来，状态条说明正在发生什么。
- **碰一下鼠标就能接管。** AI 在最前面的窗口里点击或输入时，你的输入会让它暂停，状态条上随即出现“恢复”和“停止”按钮。
- **补齐 Windows 上的空白（2026-12）：** Claude/ChatGPT 桌面应用内置的 Computer Use 会占用前台光标；Claude Code CLI 没有 GUI Computer Use；Windows-MCP 需要 Python 3.14+ 和 `uv`。
- **单个原生 Rust `.exe`：** 无需 Python 或 Node.js。随包附带的 `deskuse-tsfunnel.exe` 提供一个 `*.ts.net` HTTPS 地址，使用 OAuth 2.1 和 6 位配对码。
- **多语言界面：** 英语、简体中文和日语，Chrome 扩展有八种语言。模型读到的内容只有英语。

## 快速开始

> [!IMPORTANT]
> 审批提示**默认关闭**：AI 会直接在你真实的电脑上执行操作，不会先问你，用的是你 Windows 账户的权限。请先阅读[安全](#安全)，并使用一台你可以放心拿来试验的电脑或虚拟机。

以下步骤适用于同一台电脑上的 AI 客户端，例如 Claude Code、Cursor 或 Codex：不需要隧道，也不需要账号。本项目在 Windows 11 上开发；Windows 10 未测试。

**1. 下载并解压。** 从[发布页面][releases]下载 Windows 版 zip，[核对校验和][docs-verify]，解压到一个文件夹，例如 `C:\Tools\deskuse`；也可以[从源码构建](#从源码构建)。

<a href="https://huuufu.github.io/deskuse/zh-cn/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> 因此第一次运行时 Windows SmartScreen 会弹出警告：[会看到什么][docs-smartscreen]。

**2. 添加到你的客户端。** 在 PowerShell 里运行 `connect`，会列出这台电脑上找到的 AI 客户端；后面加上名称，就把 DeskUse 添加到那个客户端。然后重新启动该客户端。

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

它只在客户端自己的配置里加一个条目，其他内容不动：[具体怎么做][docs-connect]。它不认识的客户端，请[手动添加条目](#连接-ai-客户端)。

**3. 先试一个安全的任务。** `List my open windows and describe the screen. Do not click anything.` 然后试一个小操作：`Open Notepad and type "Hello from my AI client".`

如果哪里不正常，运行 `.\deskuse.exe doctor`，它会报告这台电脑的情况，不会改动任何东西。更多内容见[故障排查][docs-troubleshooting]。

按 **Ctrl+Alt+F12** 让一切停下；按状态条里的“恢复”让 AI 继续。以这种方式（stdio）启动时，服务器不开放网络端口，也没有控制台和托盘图标。[stdio 模式的限制][docs-stdio-limits] · [完整教程][docs-quickstart]

**如果要从云端应用连接**（Gemini 应用、claude.ai、ChatGPT 桌面应用）：服务器单独运行，随包附带的边车程序为你的电脑提供一个公网 `*.ts.net` 地址（需要 Tailscale 账号），每个新客户端都要凭只显示在你电脑上的 6 位配对码获准接入。请先阅读[远程访问][docs-remote]；如果用 Gemini 应用，还要看[目前谁能用][docs-gemini-who]。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="授权页面的截图，标题为：允许这个客户端控制这台电脑吗？左侧是谁在请求、你将允许的内容，以及一条警告：除非这台电脑运行在严格审批模式下，否则审批提示是关闭的。右侧是配对码输入框，以及“允许连接”和“拒绝”两个按钮。">
  </picture>
  <br><sub>远程客户端会在你的浏览器里打开的授权页面。真实页面，演示数据：客户端名称和它的地址都是占位内容。</sub>
</p>

## 连接 AI 客户端

服务器本身（stdio、带 OAuth 和配对的 HTTP、`observe`、`type`、`click`、`--strict-approvals`、紧急停止）已于 **2026-12-07 在 Windows 11 Build 26200 上端到端实测通过**。各客户端的配置条目，无论由 `connect` 写入还是手动添加，都**依据厂商文档整理**（核对于 2026-12-07），尚待实际运行的反馈。[报告你的结果][docs-report]。

| 客户端及教程 | 本机（stdio） | 远程（HTTPS + OAuth） |
|---|---|---|
| [Claude Code][docs-claude-code] | 支持 | 支持 |
| [Claude Desktop 和 claude.ai][docs-claude-desktop] | 支持（Claude Desktop） | 支持（自定义连接器） |
| [Cursor][docs-cursor] | 支持 | 支持 |
| [VS Code（GitHub Copilot）][docs-vscode] | 支持 | 支持（登录流程未核实） |
| [Codex CLI 和 ChatGPT 桌面应用][docs-codex] | 支持 | 支持 |
| [Gemini CLI][docs-gemini-cli] | 支持 | 支持 |
| [Antigravity][docs-antigravity] | 支持 | 支持 |
| [Cline][docs-cline] | 支持 | 支持（登录流程未核实） |
| [Gemini 应用][docs-gemini-app] | 不支持 | 支持，仅限[符合条件的账号][docs-gemini-who] |
| [Devin Desktop（原 Windsurf）][docs-devin] | 暂无配置片段 | 暂无配置片段 |
| [其他任何 MCP 客户端][docs-other] | 通用命令 | 通用端点 |

表中从 Claude Code 到 Cline 的客户端，都可以用 `deskuse.exe connect` 配好本机连接。DeskUse 单独运行时，在控制台的**连接**视图里点一下按钮也行。程序换了位置以后，要重新连接一次。

其他本机客户端，或者想手动配置时：大多数客户端只要在 MCP 配置文件里加入下面这段；[例外情况和 Windows 路径的写法规则][docs-clients]。

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

## 它能做什么

| 类别 | AI 可以要求做什么 | 需要了解 |
|---|---|---|
| **看** | 带编号元素的截图（`observe`）、按控件上的文字找控件（`find`）、读取窗口文本（`read`）、放大一小块区域（`zoom`）、窗口列表 | 截图给最前面的窗口或目标窗口中最多 120 个元素编号；`find` 不受这个数量限制。应用暴露的控件很少时，Windows OCR 可离线补充，支持你已安装的语言。桌面必须处于解锁状态。 |
| **操作** | 对控件点击、输入、滚动、拖拽或停放指针，控件可用其上的文字、编号或坐标指定；一次调用就选中菜单里的某一项（`menu: "File > Export as PDF"`）；用 `type` 选择下拉列表中的选项、填写日期或设定滑块；快捷键、窗口、剪贴板（文本和文件）、启动应用 | `role`、`near`（“Invoice 42”旁边的“Delete”）和 `nth` 用来区分相似的控件。先尝试 UI Automation，所以很多操作不会移动你的光标。菜单项在后台也能选，传统程序也一样。 |
| **在后台工作** | 使用排在你的窗口后面的那个窗口（`background: true`），你在另一个窗口里照常工作，鼠标、键盘和焦点都归你 | 在提示词里写明窗口名称和“在后台”，或在设置里把它设为默认。这时你的输入不会让 AI 暂停，叫停用的快捷键仍然有效。拖拽和右键点击需要窗口在最前面；被其他窗口完全挡住的浏览器会停止绘制画面。[教程][docs-background]。 |
| **等待与重复** | 等某个控件、某个窗口、下载完成或画面静止；一个 `batch` 最多运行 50 步；把这些步骤存成配方（recipe） | 超过时限没有等到，以 `TIMEOUT` 结束。配方不接受元素编号、截图坐标和 Chrome 页面里的步骤，也不接受看起来像密钥或密码的文本。在控制台的**配方**视图里，你可以自己查看、运行和删除配方，不需要 AI。 |
| **指给你看、请你接手** | 指出屏幕上的位置（`point`）、在状态条里显示一句话（`notify`）、遇到密码或 CAPTCHA 时交给你（`request_human`） | `point` 不点击任何东西。`request_human` 之后，只有你交还控制权，AI 才继续。 |
| **Shell** | PowerShell、`pwsh` 和 `cmd` 会话 | 以你的 Windows 账户权限运行。 |
| **文件** | 列出、读取、写入、编辑、搜索 | 文件工具拒绝向 `C:\Windows`、`C:\Program Files` 以及另外四个系统文件夹写入；Shell 命令不受这条规则约束。 |
| **文档** | 读取 Excel、Word、PDF 文本和 CSV；写入 `.xlsx` 和 `.docx` | 不需要安装 Office。写入时会直接替换同名的已有文件，不会询问；不能就地编辑，也不能读取扫描版 PDF。 |
| **浏览器** | 在 Chrome 中列出标签页、打开地址、读取页面文本 | 只适用于你自己用调试端口启动的 Chrome，而 Chrome 136 及以后的版本只为单独的配置文件开放这个端口：不是你日常用的 Chrome（日常的 Chrome 见下一行）。未测试。[教程][docs-chrome]。 |
| **你的 Chrome** | 在后台打开、读取、点击、输入、填写表单并截图，对象是你日常使用、已登录的 Chrome | 需要 DeskUse 扩展（2.1.0 或更高版本）：默认关闭，要先运行 `deskuse.exe chrome-install`，再在 Chrome 中加载该扩展（「开发者模式」，「加载已解压的扩展程序」）。只在「DeskUse」标签页组的标签页中生效；银行、支付和加密货币交易所网站以及密码框会被拒绝；运行 JavaScript 默认关闭，需要你自己开启。已在一台装有 Chrome 158 的电脑上测试。[教程][docs-chrome-ext]。 |

默认情况下，客户端只看到一个工具 `deskuse`，所以允许它一次，就等于允许了全部操作，包括 Shell 命令。加上 `--full-tools` 后，服务器会列出 41 个工具：`deskuse` 加上 40 个细分工具（[参考][docs-tools]）。`batch` 批量步骤默认以一张截图结束，显示最后一步的结果；如果只涉及文件和命令，就不返回截图。

## 安全

下面是默认行为（[完整表格][docs-defaults]）。

| AI 做什么 | 默认 | 加上 `--strict-approvals` |
|---|---|---|
| 查看屏幕、读取文件、在普通窗口中点击和输入 | 直接执行 | 直接执行 |
| 用文件工具新建、覆盖或编辑文件；运行不匹配任何高风险模式的 Shell 命令（运行脚本、`Copy-Item`、`Invoke-WebRequest`、`git push`） | 直接执行 | **直接执行：从不询问** |
| 点击“付款”“删除”或“发送”，向终端输入，关闭窗口，运行 `Remove-Item` 或 `taskkill`，启动不在允许列表中的应用 | **无需确认直接执行** | 先询问你。60 秒内没有答复则拒绝。 |
| 操作密码管理器窗口或 Windows 登录提示；点击密码框，或者向调用所指向的密码框、拥有键盘焦点的密码框输入；运行匹配破坏性模式的文本（格式化磁盘、`diskpart`、删除卷影副本）；用文件工具向 `C:\Windows` 写入；读取服务器自身的密钥 | 拒绝 | 拒绝 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark-zh-CN.webp">
    <img src="assets/readme/console-approval-light-zh-CN.webp" width="830" alt="控制台的截图。AI 请求批准在一个文件夹中运行 PowerShell 命令。卡片显示命令、程序、模型给出的理由、DeskUse 询问的原因、距离自动拒绝的倒计时，以及“仅允许这一次”“拒绝”和“10 分钟内允许同类操作”三个按钮。">
  </picture>
  <br><sub>一条高风险命令正在控制台里等待审批，只有加上 <code>--strict-approvals</code> 时才会出现。真实页面，演示数据：命令、文件夹和理由都是占位内容。</sub>
</p>

**安装之前请了解这些限制**

- **审批提示默认关闭。** 加上 `--strict-approvals` 后，执行高风险操作之前会弹出一个 Windows 对话框来询问你；服务器单独运行时，控制台里也会询问。
- **严格审批模式不覆盖写文件和普通的 Shell 命令。** 先写一个脚本再运行它，永远不会就脚本内容询问你。唯一的例外是决定 AI 客户端启动哪些程序的文件。
- **“拒绝”是按模式过滤，不是沙箱。** 路径按写出来的样子读取：`Remove-Item C:\projects\build -Recurse -Force` 会被拒绝，同一条命令写成 `.\build` 则不会。系统文件夹规则只适用于文件工具，而且有些规则不会检查 `cmd /c …` 或 `powershell -Command …` 里面的内容。
- **密码框**：向拥有焦点的密码框按快捷键或粘贴，不会被检查。
- **隧道默认为 `auto`。** 如果不通过 stdio、而是单独启动（哪怕只是双击），程序可能会把一个通往你电脑、受 OAuth 保护的端点公开到互联网上；加上 `--tunnel none` 则只在本机可用。
- **远程控制软件**：它发送的输入不会让 AI 暂停，除非开启 `control_guard.count_remote_input`。
- **只支持三种语言。** 风险关键词和敏感窗口标题只有英语、日语和简体中文版本；身份证件号码脱敏覆盖两种格式（日本的个人编号 My Number、中国大陆的居民身份证号码）。在其他语言的 Windows 上，大多数按钮匹配不到任何风险关键词，所以严格审批模式在点击它们之前不会询问。
- **屏幕上能看到的任何内容，都会以图片形式发给 AI 客户端。** 密码管理器窗口会被涂黑；不会扫描图片里的个人信息。
- **Chrome 扩展会以你的身份行事。** 安装后，每个已连接的 AI 客户端（包括远程客户端）都能在 DeskUse 标签页中使用你的 Chrome 配置文件已登录的网站。默认情况下，在那里点击「支付」或「发送」不会先询问，和在桌面上一样。[它会拒绝什么][docs-chrome-ext]。
- **提示注入。** 屏幕上、网页里和文件中的文字都可能试图向模型下指令。服务器会把屏幕文字和网页文字标记为不可信内容交给客户端，但文件内容和 Shell 输出不会被标记：这只是缓解措施，不是保证。

**你会看到什么**：AI 在桌面上操作时，DeskUse 会画出它的指针、目标外框、屏幕边缘的光和状态条；AI 在后台工作时，只显示状态条。只有状态条上的按钮接收点击。AI 的截图里不包含这个浮层。Shell、文件、文档和浏览器操作不会显示。

**接管**：AI 点击、输入、滚动或拖拽时，你动一下鼠标或键盘，它就暂停。你连续十秒没有任何输入（状态条会倒计时），控制权交还给它（`config.json` 中的 `control_guard.resume_after_idle_sec`；设为 0 关闭此功能）。如果在接下来的 30 秒内再次打断它，它会一直等到你按“恢复”。它在后台做的事不会因此暂停，要让它停下，请用“叫停”。

**叫停**：按 **Ctrl+Alt+F12**，或者使用控制台里的“停止”，或托盘里的“紧急停止”。在这个桌面上使用 DeskUse 的所有应用里，AI 都会停下，直到你在控制台、托盘或状态条里按“恢复”；AI 试图继续时，状态条会重新出现。如果快捷键被其他程序占用，它只在 AI 工作时和之后一分钟内有效。

**只看不动**：在托盘菜单或控制台里开启“只看不动”（即 `config.json` 中的 `control_guard.look_only`）后，AI 能看屏幕，也能读取文件、文档和网页，但什么都不改：不输入、不改动窗口、不启动程序、不运行命令、不写文件，也不操作浏览器。

在依赖它之前，请先阅读：[安全模型][docs-security] · [已知限制][docs-limits] · [SECURITY.md](SECURITY.md) · [威胁模型][docs-threat] · [保持掌控][docs-control] · [哪些数据会离开你的电脑][docs-privacy] · [严格审批模式][docs-strict]

## 工作原理

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="示意图。AI 客户端通过 stdio 或带 OAuth 的 HTTPS 连到 DeskUse。工具调用先经过安全检查和策略，然后去往桌面，或去往 Shell、文件、文档和浏览器。结果返回客户端。控制台、托盘和停止快捷键始终掌握在人手里。">
  </picture>
</p>

1. **你的 AI 客户端调用 `deskuse`**，通过 stdio，或者通过 HTTPS 并带上 OAuth 令牌。
2. **服务器先做检查**：紧急停止、你最近的输入、目标窗口、元素、策略。
3. **找控件时**，它先按文字查询 UI Automation，再用 Windows OCR 在像素里找。**“看”的时候**，它截取屏幕，涂黑敏感窗口，读取控件，需要时补充 OCR 文字，并给每个元素编号。
4. **点击时**，它依次尝试 UI Automation 操作、向控件发送消息、真实的鼠标。**输入时**，它先点一下输入框，再像用键盘那样逐个字符地输入。在后台时，它既不用你的鼠标，也不用你的键盘。
5. **画面静止后返回**：结果、点中了什么、什么发生了变化，以及一张新截图。更多：[工作原理][docs-how]。

在实测所用的电脑上，观测一个小窗口耗时 50 到 55 ms（2.1.1 为 460 到 485 ms），观测 Chrome 里的一个网页约 100 ms（2.1.1 为 285 到 320 ms）；画面静止后，取得操作后的图片耗时 28 到 45 ms（2.1.1 为 93 到 102 ms）。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark-zh-CN.webp">
    <img src="assets/readme/console-light-zh-CN.webp" width="830" alt="AI 工作时控制台的截图。桌面画面上能看到 AI 的指针、琥珀色光晕，以及它正在点击的菜单项外的方框。旁边是最近操作的时间线和每一步的用时。顶部的状态条说明此刻在做什么，并有“暂停”和“停止”按钮。">
  </picture>
  <br><sub>控制台位于 <code>http://127.0.0.1:18765/ui</code>，只有服务器单独运行（而不是通过 stdio）时才有。真实页面，演示数据：应用、日志条目和耗时都是占位内容，不是实测数据。</sub>
</p>

## 和其他方案相比

最后核对：2026-12-03。我们这一列来自源代码，另一列来自该项目自己的 README。“未找到”指我们在那里没有看到该功能，并不代表没有。[全部行、更多项目和出处][docs-compare]。

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 需要安装的运行时 | 无：原生 `.exe`；内置隧道使用随包附带的第二个 `.exe` | Python 3.14+ 和 `uv` |
| 内置公网 HTTPS 地址 | 有，通过随包附带的 Tailscale Funnel 边车程序；需要 Tailscale 账号 | 未找到 |
| 高风险操作前先询问 | **默认关闭**；`--strict-approvals` 为高风险清单上的操作开启提示 | 每次 AI 开始控制前有同意倒计时；倒计时无人应答则开始控制 |
| 遥测 | 源代码中未发现它自己的遥测（2026-12-03）；随包附带的 Tailscale 边车程序会上传 Tailscale 的客户端日志 | 匿名使用数据，默认开启，可选择关闭 |
| 过往记录 | 新项目，2026-12-07 首次发布 | 自 2025-06 起发布 21 个版本；已列入 Claude 的连接器目录 |

别的方案更强的地方：Windows-MCP 是成熟的 Windows 服务器，用户群大得多；如果你想要久经检验的选择，并且装了 Python，就从它开始。[Desktop Commander][c-dc] 能编辑已有的 Excel 和 Word 文件。[clawdcursor][c-clawdcursor] 和 [agent-desktop][c-agent-desktop] 还能在 macOS 和 Linux 上运行。这四个项目都能通过包管理器、Registry 或目录安装。[Claude Desktop 和 ChatGPT 桌面应用内置的 Computer Use][docs-builtin] 是厂商自家的功能，不需要配置。

## 常见问题

**Gemini 能控制我的 Windows 电脑吗？**
能，通过远程模式：你的电脑得到一个受 OAuth 2.1 和配对码保护的 `*.ts.net/mcp` 地址，把它添加到 Gemini 网页版的 **Settings → Connectors → + Custom**（之后网页和手机都能用）。Google 帮助页写明需要美国 / 18+ / 个人账号 / 开启 History / 英语；截至 2026 年 12 月，部分美国以外的个人账号也能看到自定义连接器界面，请以你自己的 Gemini 设置菜单为准。通过 Gemini 应用本身的完整流程还没有做过端到端测试。

**我能看着 AI 操作，同时自己也用电脑吗？**
可以。它的指针和状态条显示它在桌面上做什么。让它[在后台工作][docs-background]，它就使用排在你后面的窗口，鼠标和键盘仍归你。否则你和它共用一套鼠标和键盘：它操作时，你的输入会让它暂停；在两次操作之间，下一次操作要等你停手满 1.5 秒，大约四秒仍等不到就失败。[保持掌控][docs-control]。

**AI 每次点击之前都需要截图吗？**
不需要。它可以直接说出控件的名称，操作后拿到一张新截图。没有名称的图标仍然要先截图。

**会发送遥测数据吗？哪些数据会离开我的电脑？**
DeskUse 自己没有遥测、崩溃报告或更新检查（源代码审计，2026-12-03）。随包附带的 Tailscale 边车程序（启动时没有加 `--stdio` 或 `--tunnel none` 就可能启动它）会上传 Tailscale 自己的客户端日志。AI 观测到的所有内容都会发给你连接的 AI 客户端。[哪些数据会离开你的电脑][docs-privacy]。

更多：[常见问题][docs-faq] · [故障排查][docs-troubleshooting]

## 从源码构建

需要 Windows 11、Rust 1.89 或更高版本（stable，MSVC 目标）以及 Microsoft C++ Build Tools；只有 Tailscale 边车程序需要 Go。

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

构建结果是 `target\release\deskuse.exe`；在它所在的文件夹里，从[快速开始](#快速开始)的第 2 步继续。`scripts\build-release.ps1` 会打包一个与正式发布版类似的 zip，但不含许可证文件，这些文件只有发布流程才会添加。详见[从源码构建][docs-build]和 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 已知不足

完整列表见[已知限制][docs-limits]和 [SECURITY.md](SECURITY.md#known-limitations)。最需要注意的几点：

- **尚未具备**：安装程序；winget、Scoop 或 MCP Registry 的收录（[文件已准备好](packaging/README.md)，但都没有提交）；该扩展在 Chrome 应用商店的上架；明确的最低 Windows 版本；以及来自不止一台电脑的性能数据。
- **远程访问**：不强制执行 OAuth 作用域，所以已配对的客户端可以使用所有操作；令牌以未加密的形式存放；没有用来列出或撤销已配对客户端的界面。
- **隔离**：只有 `host` 模式是完整的，Shell 和文件操作始终在主机上运行。如果需要真正的隔离边界，请[在虚拟机中运行][docs-vm]，或者使用单独的 Windows 账户。

版本变化：[CHANGELOG.md](CHANGELOG.md)。

## 参与贡献、安全问题与支持

- **参与贡献**：见 [CONTRIBUTING.md](CONTRIBUTING.md) 和[行为准则](CODE_OF_CONDUCT.md)。客户端兼容性报告和界面翻译最有帮助。
- **报告漏洞**：请按 [SECURITY.md](SECURITY.md) 中的说明私下报告，不要公开提 issue。
- **获取帮助**：[SUPPORT.md](SUPPORT.md)、[文档][docs]和 [Discussions][discussions]。

## 社区与友链

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> 本项目认可并支持 [LINUX DO](https://linux.do) 社区。

## 许可证与声明

以 [MIT 许可证](LICENSE)发布。第三方组件列在 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 中；随包附带的边车程序内嵌了 Tailscale 的 `tsnet` 库。编号标记沿用 Set-of-Mark 提示技术。

**DeskUse 是独立的开源项目，与 Google 无关联，非官方项目，也没有得到 Google 的认可或赞助。** Gemini 是 Google LLC 的商标。Windows 是 Microsoft 的商标。所有其他产品名称均为其各自所有者的商标，在此仅用于说明兼容性。

[releases]: https://github.com/huuufu/deskuse/releases
[discussions]: https://github.com/huuufu/deskuse/discussions
[docs]: https://huuufu.github.io/deskuse/zh-cn/
[docs-quickstart]: https://huuufu.github.io/deskuse/zh-cn/start/quickstart/
[docs-verify]: https://huuufu.github.io/deskuse/zh-cn/start/install/#verify-the-download
[docs-smartscreen]: https://huuufu.github.io/deskuse/zh-cn/help/smartscreen/
[docs-remote]: https://huuufu.github.io/deskuse/zh-cn/guides/remote-access/
[docs-strict]: https://huuufu.github.io/deskuse/zh-cn/guides/strict-approvals/
[docs-background]: https://huuufu.github.io/deskuse/zh-cn/guides/work-in-background/
[docs-chrome]: https://huuufu.github.io/deskuse/zh-cn/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/zh-cn/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/zh-cn/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/zh-cn/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/zh-cn/clients/
[docs-connect]: https://huuufu.github.io/deskuse/zh-cn/clients/#with-one-command
[docs-stdio-limits]: https://huuufu.github.io/deskuse/zh-cn/clients/#limits-of-stdio-mode
[docs-report]: https://huuufu.github.io/deskuse/zh-cn/clients/#report-your-result
[docs-claude-code]: https://huuufu.github.io/deskuse/zh-cn/clients/claude-code/
[docs-claude-desktop]: https://huuufu.github.io/deskuse/zh-cn/clients/claude-desktop/
[docs-cursor]: https://huuufu.github.io/deskuse/zh-cn/clients/cursor/
[docs-vscode]: https://huuufu.github.io/deskuse/zh-cn/clients/vscode-copilot/
[docs-codex]: https://huuufu.github.io/deskuse/zh-cn/clients/codex/
[docs-gemini-cli]: https://huuufu.github.io/deskuse/zh-cn/clients/gemini-cli/
[docs-antigravity]: https://huuufu.github.io/deskuse/zh-cn/clients/antigravity/
[docs-cline]: https://huuufu.github.io/deskuse/zh-cn/clients/cline/
[docs-devin]: https://huuufu.github.io/deskuse/zh-cn/clients/devin-desktop/
[docs-other]: https://huuufu.github.io/deskuse/zh-cn/clients/other-clients/
[docs-gemini-app]: https://huuufu.github.io/deskuse/zh-cn/clients/gemini-app/
[docs-gemini-who]: https://huuufu.github.io/deskuse/zh-cn/clients/gemini-app/#who-can-use-this-today
[docs-tools]: https://huuufu.github.io/deskuse/zh-cn/reference/tools/
[docs-defaults]: https://huuufu.github.io/deskuse/zh-cn/concepts/security-model/#what-runs-without-asking
[docs-security]: https://huuufu.github.io/deskuse/zh-cn/concepts/security-model/
[docs-threat]: https://huuufu.github.io/deskuse/zh-cn/concepts/threat-model/
[docs-control]: https://huuufu.github.io/deskuse/zh-cn/concepts/human-control/
[docs-privacy]: https://huuufu.github.io/deskuse/zh-cn/concepts/privacy/
[docs-how]: https://huuufu.github.io/deskuse/zh-cn/concepts/how-it-works/
[docs-compare]: https://huuufu.github.io/deskuse/zh-cn/compare/
[docs-builtin]: https://huuufu.github.io/deskuse/zh-cn/compare/built-in-computer-use/
[docs-faq]: https://huuufu.github.io/deskuse/zh-cn/help/faq/
[docs-troubleshooting]: https://huuufu.github.io/deskuse/zh-cn/help/troubleshooting/
[docs-limits]: https://huuufu.github.io/deskuse/zh-cn/help/known-limitations/
[c-windows-mcp]: https://github.com/CursorTouch/Windows-MCP
[c-clawdcursor]: https://github.com/AmrDab/clawdcursor
[c-dc]: https://github.com/wonderwhy-er/DesktopCommanderMCP
[c-agent-desktop]: https://github.com/vercel-labs/agent-desktop
