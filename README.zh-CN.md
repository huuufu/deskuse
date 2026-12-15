<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>让 Gemini、Claude、ChatGPT 或任意 MCP 客户端操控你的 Windows 电脑——支持网页端、手机端与本机。</b><br>
  Google 官方 Gemini Computer Use 目前仅支持 Mac。DeskUse 用一个原生 Rust <code>.exe</code>（无需 Python 或 Node.js），把 Windows 桌面安全接入 Gemini 网页/手机端、claude.ai、ChatGPT，以及 Claude Code、Cursor、Codex 等本机智能体。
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
  <img src="assets/readme/demo.gif" width="830" alt="Windows 11 真机录屏：DeskUse 完成 OAuth 2.1 PKCE 配对、UIA + Set-of-Mark 识别、自动输入与无光标保存、原生审批弹窗拦截高风险 Delete File 按钮，以及紧急停止拦截。">
  <br><sub><b>Windows 11 真机实录（非模拟图）：</b>OAuth 2.1 PKCE 配对 &rarr; UIA + Set-of-Mark <code>observe</code> &rarr; 自动输入与无光标 UIA <code>click</code> 保存 &rarr; 原生 Windows 审批弹窗拦截高风险 <code>Delete File</code> &rarr; 紧急停止拦截。</sub>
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

DeskUse 是一款开源的 **Windows Computer Use MCP 服务器**——最初就是为了让 **Gemini 网页端与手机 App**（以及 **claude.ai**、**ChatGPT** 等远程 AI 客户端）安全控制你的 Windows 电脑，同时也支持 **Claude Code**、**Cursor**、**Codex**、**VS Code** 等本机编程智能体通过 stdio 零依赖操控桌面。

- **精准补齐 Windows 空白（2026-12）：** Google 官方 Gemini Computer Use 仅支持 Mac；Claude/ChatGPT 桌面内置版在 Windows 上会前台抢鼠标；Claude Code CLI 本身没有内置 GUI Computer Use；Windows-MCP 需要安装 Python 3.14+ 和 `uv`。
- **单文件原生 Rust `.exe`：** 无需安装 Python 或 Node.js；随包附带 `deskuse-tsfunnel.exe` 一键生成 `*.ts.net` 公网 HTTPS 地址，采用 OAuth 2.1（含 60 秒 refresh token 幂等宽限期兼容）+ 6 位配对码保护。
- **UIA 优先少抢鼠标 + 离线 OCR 降级可用：** 优先通过 Windows UI Automation（`ValuePattern` / `InvokePattern`）操作控件，并同时提供 Set-of-Mark 编号截图与离线 Windows OCR 文本列表——即使某些远程客户端剥离 MCP 二进制图片块，仍可依靠结构化 UI 文本工作。
- **三语界面：** 控制台、托盘、原生对话框和[文档][docs]原生提供英语、简体中文与日语，Chrome 扩展提供本 README 所列的八种语言；模型读取内容统一为英语。

## 快速开始

> [!IMPORTANT]
> 审批提示**默认关闭**：AI 会直接在你真实的电脑上执行操作，不会先问你，用的是你 Windows 账户的权限。请先阅读[安全](#安全)，并使用一台你可以放心拿来试验的电脑或虚拟机。

以下步骤适用于同一台电脑上的 Claude Code：不需要隧道，也不需要账号。本项目在 Windows 11 上开发；Windows 10 未测试。

**1. 下载并解压。** 从[发布页面][releases]下载 Windows 版 zip，[核对校验和][docs-verify]，然后解压到一个文件夹，例如 `C:\Tools\deskuse`。如果发布页面是空的，说明第一个版本还没有发布：请改为[从源码构建](#从源码构建)。

<a href="https://huuufu.github.io/deskuse/zh-cn/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> 程序目前尚未做代码签名，所以第一次运行时 Windows SmartScreen 会弹出警告：[会看到什么][docs-smartscreen]。

**2. 检查电脑。** `doctor` 会输出一份 JSON 报告，不会改动任何东西；`winrt_ocr_available` 应为 `true`。

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. 添加到 Claude Code。** 在命令提示符（`cmd`）中原样粘贴这四行；如果你解压到了别的文件夹，请把路径换成你自己的文件夹：

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

之所以用命令提示符，是因为只有在那里 `^` 才表示续行，而且 `--` 会原样传下去；`--` 之后的所有内容，就是 Claude Code 要运行的命令。

**4. 检查配置。** `claude mcp get deskuse` 显示的参数必须是 `serve --stdio`；在 Claude Code 里输入 `/mcp`，应能看到 `deskuse` 显示为已连接（这是根据 Claude Code 文档得出的预期，还没有人记录过这一步的实际运行）。

**5. 先试一个安全的任务。** 问它：`List my open windows and describe the screen. Do not click anything.` 然后试一个小操作：`Open Notepad and type "Hello from my AI client".`

按 **Ctrl+Alt+F12** 可以让一切停下。以这种方式（stdio）启动时，服务器不开放网络端口，不启动隧道，也没有控制台：没有审批提示，停下之后要在客户端里重启它。[stdio 模式的限制][docs-stdio-limits] · [完整教程][docs-quickstart]

**如果要从云端应用连接**（Gemini 应用、claude.ai、ChatGPT 桌面应用）：服务器单独运行，随包附带的边车程序为你的电脑提供一个公网 `*.ts.net` 地址（需要 Tailscale 账号），每个新客户端都要凭只显示在你电脑上的 6 位配对码获准接入。请先阅读[远程访问][docs-remote]；如果用 Gemini 应用，还要看[目前谁能用][docs-gemini-who]。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="授权页面的截图，标题为：允许这个客户端控制这台电脑吗？左侧是谁在请求（客户端名称标注为未经验证）及其返回地址；你将允许的内容（查看屏幕、使用鼠标和键盘、运行 Shell 命令和修改文件）；以及一条警告：除非这台电脑运行在严格审批模式下，否则审批提示是关闭的。右侧是配对码输入框、一条“只有这次连接是你本人发起的才继续”的警告，以及“允许连接”和“拒绝”两个按钮。">
  </picture>
  <br><sub>远程客户端会在你的浏览器里打开的授权页面。真实页面，演示数据：客户端名称和它的地址都是占位内容。</sub>
</p>

## 连接 AI 客户端

服务器核心全链路（`doctor`、stdio MCP、HTTP + OAuth 2.1 PKCE + 6 位配对码、UIA/Set-of-Mark `observe`、`type`、无光标 `click`、`--strict-approvals` 原生审批弹窗拦截与紧急停止）已于 **2026-12-07 在 Windows 11 Build 26200 上端到端实测通过**。下表各第三方客户端配置片段**依据厂商文档整理**（核对于 2026-12-07），欢迎社区提交实测反馈：[报告你的结果][docs-report]。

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

大多数本机客户端只要在 MCP 配置文件里加入下面这段；[例外情况和 Windows 路径的写法规则][docs-clients]。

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
| **看** | 带编号元素的截图；窗口列表 | UI Automation（UI 自动化）读取最前面的窗口或目标窗口，最多 120 个元素。某个应用暴露的元素很少时，Windows OCR 会离线补充文字行，支持你已安装的语言。桌面必须处于解锁状态。 |
| **操作** | 点击、输入、快捷键、滚动、拖拽、窗口、剪贴板、启动应用 | 先尝试 UI Automation，所以很多操作不会移动你的光标。 |
| **Shell** | PowerShell、`pwsh` 和 `cmd` 会话 | 以你的 Windows 账户权限运行。 |
| **文件** | 列出、读取、写入、编辑、搜索 | 文件工具拒绝向 `C:\Windows`、`C:\Program Files` 以及另外四个系统文件夹写入；Shell 命令不受这条规则约束。 |
| **文档** | 读取 Excel、Word、PDF 文本和 CSV；写入 `.xlsx` 和 `.docx` | 不需要安装 Office。写入时会直接替换同名的已有文件，不会询问；不能就地编辑，也不能读取扫描版 PDF。 |
| **浏览器** | 在 Chrome 中列出标签页、打开地址、读取页面文本 | 只适用于你自己用调试端口启动的 Chrome，而 Chrome 136 及以后的版本只为单独的配置文件开放这个端口：不是你日常用的 Chrome（日常的 Chrome 见下一行）。未测试。[教程][docs-chrome]。 |
| **你的 Chrome** | 在后台打开、读取、点击、输入、填写表单并截图，对象是你日常使用、已登录的 Chrome | 需要 DeskUse 扩展（2.1.0 或更高版本）：默认关闭，要先运行 `deskuse.exe chrome-install`，再在 Chrome 中加载该扩展（「开发者模式」，「加载已解压的扩展程序」）。只在「DeskUse」标签组的标签页中生效；银行、支付和加密货币交易所网站以及密码框会被拒绝；运行 JavaScript 默认关闭，需要你自己开启。已在一台装有 Chrome 158 的电脑上测试。[教程（英文）][docs-chrome-ext]。 |

默认情况下，客户端只看到一个工具 `deskuse`，所以允许它一次，就等于允许了全部操作，包括 Shell 命令。加上 `--full-tools` 后，服务器会列出 35 个工具：`deskuse` 加上 34 个细分工具（[参考][docs-tools]）。`batch` 批量步骤默认会以一张截图和最前面窗口的标题结束，即使其中没有任何步骤涉及屏幕。

## 安全

一个会移动你鼠标的工具，应该说清楚它会自行做哪些事。下面是默认行为（[完整表格][docs-defaults]）。

| AI 做什么 | 默认 | 加上 `--strict-approvals` |
|---|---|---|
| 查看屏幕、读取文件、在普通窗口中点击和输入 | 直接执行 | 直接执行 |
| 用文件工具新建、覆盖或编辑文件；运行不匹配任何高风险模式的 Shell 命令（运行脚本、`Copy-Item`、`Invoke-WebRequest`、`git push`） | 直接执行 | **直接执行：从不询问** |
| 点击“付款”“删除”或“发送”，向终端输入，关闭窗口，运行 `Remove-Item` 或 `taskkill`，启动不在允许列表中的应用 | **无需确认直接执行** | 先询问你。60 秒内没有答复则拒绝。 |
| 操作密码管理器窗口或 Windows 登录提示；点击密码框，或者向调用所指向的密码框、拥有键盘焦点的密码框输入；运行匹配破坏性模式的文本（格式化磁盘、`diskpart`、删除卷影副本）；用文件工具向 `C:\Windows` 写入；读取服务器自身的密钥 | 拒绝 | 拒绝 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="控制台的截图，此时有一个操作正在等待审批。当前控制状态：AI 正在控制，旁边是“暂停 AI”和“紧急停止”按钮。下方是一张标题为“正在等待你审批”的卡片：操作（关闭一个窗口），工具、程序、规则和窗口，模型给出的理由，距离自动拒绝的倒计时，以及“仅允许这一次”“10 分钟内允许同类操作”和“拒绝”三个按钮。再往下是三张状态卡片：可访问范围、AI 客户端，以及审批提示：已开启。">
  </picture>
  <br><sub>一项高风险操作正在控制台里等待审批，只有加上 <code>--strict-approvals</code> 时才会出现。真实页面，演示数据：请求、客户端和窗口都是占位内容。</sub>
</p>

**安装之前请了解这些限制**

- **审批提示默认关闭。** 要开启它，需要加上 `--strict-approvals`，并让服务器单独运行：通过 stdio 连接时，没有任何界面能显示询问，所以高风险操作会在 60 秒后被拒绝。
- **严格审批模式从不覆盖写文件和普通的 Shell 命令。** 先写一个脚本再运行它，永远不会就脚本内容询问你。
- **“拒绝”是按模式过滤，不是沙箱。** 路径按写出来的样子读取：`Remove-Item C:\projects\build -Recurse -Force` 会被拒绝，同一条命令写成 `.\build` 则不会。系统文件夹规则只适用于文件工具，而且有些规则不会检查 `cmd /c …` 或 `powershell -Command …` 里面的内容。
- **密码框**：向拥有焦点的密码框按快捷键或粘贴，不会被检查。
- **隧道默认为 `auto`。** 如果不通过 stdio、而是单独启动（哪怕只是双击），程序可能会把一个通往你电脑、受 OAuth 保护的端点公开到互联网上；加上 `--tunnel none` 则只在本机可用。
- **只支持三种语言。** 风险关键词和敏感窗口标题只有英语、日语和简体中文版本，身份证件号码脱敏只覆盖两种格式（日本的个人编号 My Number、中国大陆的居民身份证号码）。在其他语言的 Windows 上，用该语言标注的按钮大多匹配不到任何风险关键词，所以严格审批模式在点击它们之前不会询问。
- **屏幕上能看到的任何内容，都会以图片形式发给 AI 客户端。** 密码管理器窗口会被涂黑；不会扫描图片里的个人信息。
- **Chrome 扩展会以你的身份行事。** 安装后，每个已连接的 AI 客户端（包括远程客户端）都能在 DeskUse 标签页中使用你的 Chrome 配置文件已登录的网站。默认情况下，在那里点击「支付」或「发送」不会先询问，和在桌面上一样。[它会拒绝什么][docs-chrome-ext]。
- **提示注入。** 屏幕上、网页里和文件中的文字都可能试图向模型下指令。服务器会把屏幕文字和网页文字标记为不可信内容交给客户端，但文件内容和 Shell 输出不会被标记：这只是缓解措施，不是保证。

**叫停**：按 **Ctrl+Alt+F12**，或者使用控制台或托盘里的“紧急停止”。一切都会停下，直到你在那里恢复（通过 stdio 时，要在客户端里重启服务器）。如果快捷键被其他程序占用，只有按钮可用。**接管**：AI 发送输入时，你一动鼠标或键盘，它就会暂停，直到你让它恢复。

在依赖它之前，请先阅读：[安全模型][docs-security] · [已知限制][docs-limits] · [SECURITY.md](SECURITY.md) · [威胁模型][docs-threat] · [随时叫停 AI][docs-control] · [哪些数据会离开你的电脑][docs-privacy] · [严格审批模式][docs-strict]

## 工作原理

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="示意图。AI 客户端通过 stdio 或带 OAuth 的 HTTPS 连接 DeskUse。在服务器内部，工具调用先经过安全检查和策略，然后要么去往桌面（观测和执行），要么去往 Shell、文件、文档和浏览器。结果返回客户端。控制台、托盘和停止快捷键始终掌握在人手里。">
  </picture>
</p>

1. **你的 AI 客户端调用 `deskuse`**，通过 stdio，或者通过 HTTPS 并带上 OAuth 令牌。
2. **服务器先做检查**：紧急停止、你最近的输入、目标窗口、元素、策略。
3. **“看”的时候**，它截取屏幕，涂黑敏感窗口，读取 UI Automation 树，需要时补充 OCR 文字，并给每个元素编号。
4. **“做”的时候**，它依次尝试 UI Automation 操作、向控件发送消息、真实的鼠标和键盘输入。
5. **它返回结果**，并附上一张最新截图。更多：[工作原理][docs-how]。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="控制台的截图。当前控制状态：就绪，旁边是“暂停 AI”和“紧急停止”按钮以及快捷键 Ctrl+Alt+F12。三张状态卡片：可访问范围：互联网；AI 客户端：活跃；审批提示：已关闭，并注明高风险操作无需确认直接执行。下方依次是：连接 AI 客户端，包含一个占位的 MCP 地址、一个配对码，以及“远程应用”“Gemini 应用”和“本机上的智能体”三个标签页；最新观测，显示一张演示用的示例图片；活动记录，列出各次工具调用及其结果。">
  </picture>
  <br><sub>控制台位于 <code>http://127.0.0.1:18765/ui</code>，只有服务器单独运行（而不是通过 stdio）时才有。真实页面，演示数据：地址、配对码、观测图片以及每条日志和耗时都是占位内容，不是实测数据。</sub>
</p>

## 和其他方案相比

最后核对：2026-12-03。我们这一列来自源代码，另一列来自该项目自己的 README。“未找到”指我们在那里没有看到该功能，并不代表没有。[全部行、更多项目和出处][docs-compare]。

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 需要安装的运行时 | 无：原生 `.exe`；内置隧道使用随包附带的第二个 `.exe` | Python 3.14+ 和 `uv` |
| 内置公网 HTTPS 地址 | 有，通过随包附带的 Tailscale Funnel 边车程序；需要 Tailscale 账号 | 未找到 |
| 高风险操作前先询问 | **默认关闭**；`--strict-approvals` 为高风险清单上的操作开启提示（仅限 HTTP 模式） | 每次 AI 开始控制前有同意倒计时；倒计时无人应答则开始控制 |
| 遥测 | 源代码中未发现它自己的遥测（2026-12-03）；随包附带的 Tailscale 边车程序只要运行，就会上传 Tailscale 的客户端日志 | 匿名使用数据，默认开启，可选择关闭 |
| 过往记录 | 新项目，没有发布历史 | 自 2025-06 起发布 21 个版本；已列入 Claude 的连接器目录 |

别的方案更强的地方：Windows-MCP 是成熟的 Windows 服务器，用户群大得多；如果你想要久经检验的选择，并且装了 Python，就从它开始。[Desktop Commander][c-dc] 能编辑已有的 Excel 和 Word 文件。[clawdcursor][c-clawdcursor] 和 [agent-desktop][c-agent-desktop] 还能在 macOS 和 Linux 上运行。这四个项目都能通过包管理器、Registry 或目录安装；DeskUse 则要手动下载一个未签名的程序。[Claude Desktop 和 ChatGPT 桌面应用内置的 Computer Use][docs-builtin] 是厂商自家的功能，不需要配置。

## 常见问题

**Gemini 能控制我的 Windows 电脑吗？**
能，这正是远程模式的核心场景。Google 官方 Gemini 应用自带的 Computer Use 目前仅支持 Mac；通过 DeskUse，你可以把受 OAuth 2.1 + 6 位配对码保护的 `*.ts.net/mcp` 地址添加到 Gemini 网页端的 **Settings → Connectors → + Custom**（随后网页端和手机 App 均可使用）。Google 帮助页仍写明美国 / 18+ / 个人号 / 开启 History / 英语限制，但截至 2026 年 12 月，部分美国以外地区的个人账号也已陆续可见该入口，请以你自己账号设置页为准。DeskUse 同时内置了 60 秒 refresh token 幂等宽限期以提升远程 OAuth 稳定性。

**会发送遥测数据吗？哪些数据会离开我的电脑？**
DeskUse 自己没有遥测、崩溃报告或更新检查（源代码审计，2026-12-03）。随包附带的 Tailscale 边车程序会连接 Tailscale，并上传 Tailscale 自己的客户端日志；只要启动时没有加 `--stdio` 或 `--tunnel none`，就可能启动这个程序。AI 观测到的所有内容都会发给你连接的 AI 客户端。[哪些数据会离开你的电脑][docs-privacy]。

**这是 Google 的产品吗？**
不是。DeskUse 是独立的开源项目，与 Google 无关联。

更多：[常见问题][docs-faq] · [故障排查][docs-troubleshooting]

## 从源码构建

需要 Windows 11、Rust 1.89 或更高版本（stable，MSVC 目标）以及 Microsoft C++ Build Tools；只有 Tailscale 边车程序需要 Go。

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

构建结果是 `target\release\deskuse.exe`；按[快速开始](#快速开始)操作时，凡是出现 `C:\Tools\deskuse` 的地方，都换成这个 `target\release` 文件夹的完整路径。`scripts\build-release.ps1` 会打包一个与正式发布版类似的 zip，但不含许可证文件，这些文件只有发布流程才会添加。详见[从源码构建][docs-build]和 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 已知不足

完整列表见[已知限制][docs-limits]和 [SECURITY.md](SECURITY.md#known-limitations)。最需要注意的几点：

- **尚未具备**：安装程序；winget、Scoop 或 MCP Registry 的收录（[文件已准备好](packaging/README.md)，但都没有提交）；该扩展在 Chrome 应用商店的上架；明确的最低 Windows 版本；任何性能测量。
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
[docs-chrome]: https://huuufu.github.io/deskuse/zh-cn/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/zh-cn/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/zh-cn/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/zh-cn/clients/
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
