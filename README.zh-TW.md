<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>讓 Gemini、Claude、ChatGPT 或任何 MCP 用戶端操作你的 Windows 電腦，並在螢幕上看到它在做什麼。</b><br>
  Google 官方 Gemini Computer Use 僅支援 Mac。DeskUse 把 Windows 上的 Computer Use（讓 AI 操作電腦）帶到 Gemini 應用程式（網頁與手機）、claude.ai、ChatGPT、Claude Code、Cursor 和 Codex。單一原生 Rust <code>.exe</code>，免安裝 Python 或 Node.js。
</p>

<p align="center">
  <b>狀態：</b>核心 stdio 與 HTTP/OAuth 流程已於 2026-12-07 在 Windows 11 實機驗證；各第三方用戶端設定依廠商文件整理。執行檔尚未經過程式碼簽署。<br>
  獨立的開源專案，與 Google 沒有任何關聯。
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <b>繁體中文</b> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <sub>本程式的介面與說明文件網站只提供英文、簡體中文和日文；在繁體中文版 Windows 上，介面會以英文顯示（刻意不改用簡體中文）。本 README 為譯文，如與英文版 README 有出入，以英文版為準。</sub>
</p>

<p align="center">
  <img src="assets/readme/demo.webp" width="830" alt="動畫：帶琥珀色光暈的指標飛到搜尋欄並輸入，匯出找到的兩張發票；有人移動滑鼠時它停手，按下 Resume 後繼續，並指出其中一張發票。">
  <br><sub><b>AI 工作時你看到的畫面。</b>它找到輸入欄、輸入、匯出結果；你一碰滑鼠它就停手；你按 <b>Resume</b>，或停止操作十秒後，它再繼續。畫面由 DeskUse 自己的浮層程式碼繪製，應用程式是範例。</sub>
</p>

<p align="center">
  <a href="#快速開始">快速開始</a> ·
  <a href="#連接你的-ai-用戶端">用戶端</a> ·
  <a href="#安全性">安全性</a> ·
  <a href="#運作方式">運作方式</a> ·
  <a href="#與其他專案比較">比較</a> ·
  <a href="#常見問題">常見問題</a> ·
  <a href="https://huuufu.github.io/deskuse/">說明文件</a>
</p>

## 這是什麼？

DeskUse 是開源的 **Windows Computer Use MCP 伺服器**：雲端 AI 應用程式（**Gemini 應用程式**、**claude.ai**、**ChatGPT**）透過 HTTPS 連線，本機的程式設計代理（**Claude Code**、**Cursor**、**Codex**、**VS Code**）透過 stdio 連線。

- **用名稱指定控制項，不必在螢幕截圖裡尋找。** AI 只要送出 `click` 並帶上 `find: "Save"`。如果有好幾個控制項同樣符合，它拿到的是一份清單，而不是用猜的。
- **畫面靜止後才回傳圖片。** 操作在畫面不再變化之後回傳螢幕截圖，並說明點到了什麼、什麼改變了。
- **AI 在做什麼，你看得見。** 它有自己的指標，帶著一圈柔光和「Controlling the pointer」字樣。目標會以外框標示，狀態條說明目前正在做什麼。
- **碰一下滑鼠就能接手。** AI 在前景視窗中點選或輸入時，你的輸入會讓它暫停，狀態條隨即出現 Resume（恢復）和 Stop（停止）按鈕。
- **補上 Windows 的缺口（2026-12）：** Claude／ChatGPT 桌面版內建的 Computer Use 會占用前景游標；Claude Code CLI 沒有 GUI Computer Use；Windows-MCP 需要 Python 3.14+ 和 `uv`。
- **單一原生 Rust `.exe`：** 免安裝 Python 或 Node.js。隨附的 `deskuse-tsfunnel.exe` 會加上一個 `*.ts.net` HTTPS 位址，採用 OAuth 2.1 和 6 位數配對碼。
- **多語言介面：** 英文、簡體中文和日文，Chrome 擴充功能提供八種語言。模型讀取的內容只有英文。

## 快速開始

> [!IMPORTANT]
> 核准提示**預設為關閉**：AI 會在你真正的電腦上不經詢問直接行動，並擁有你 Windows 帳戶的權限。請先閱讀[安全性](#安全性)，並使用一台可以放心實驗的電腦或虛擬機器。

以下步驟適用於同一台電腦上的 AI 用戶端，例如 Claude Code、Cursor 或 Codex：不需要通道，也不需要帳戶。本專案在 Windows 11 上開發；Windows 10 未經測試。

**1. 下載並解壓縮**。從 [Releases 頁面][releases]取得 Windows 版 zip，[驗證總和檢查碼][docs-verify]，再解壓縮到資料夾，例如 `C:\Tools\deskuse`；也可以[從原始碼建置](#從原始碼建置)。

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> 因此第一次執行時，Windows SmartScreen 會發出警告：[會發生什麼事][docs-smartscreen]。

**2. 加入你的用戶端**。在 PowerShell 中執行 `connect`，會列出在這台電腦上找到的 AI 用戶端；後面加上名稱，就會把 DeskUse 加入那個用戶端。完成後請重新啟動該用戶端。

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

它只在用戶端自己的設定中加入一個項目，其餘內容維持原樣：[運作細節][docs-connect]。它不認得的用戶端，請[手動加入設定](#連接你的-ai-用戶端)。

**3. 先試一個安全的任務**。`List my open windows and describe the screen. Do not click anything.` 然後試個小任務：`Open Notepad and type "Hello from my AI client".`

如果有哪裡不正常，請執行 `.\deskuse.exe doctor`，它會回報這台電腦的狀況，不會變更任何東西。更多說明請見[疑難排解][docs-troubleshooting]。

**Ctrl+Alt+F12** 可停止一切；按狀態條上的 Resume 讓 AI 繼續。以這種方式（stdio）啟動時，伺服器不會開放網路連接埠，也沒有主控台和系統匣圖示。[stdio 模式的限制][docs-stdio-limits] · [完整步驟][docs-quickstart]

**改從雲端應用程式連線**（Gemini 應用程式、claude.ai、ChatGPT 桌面版）：伺服器單獨執行，隨附的輔助程式會讓你的電腦取得公開的 `*.ts.net` 位址（需要 Tailscale 帳戶），而每個新的用戶端，都要用只顯示在你電腦上的 6 位數配對碼來核准。請先閱讀[遠端存取][docs-remote]；若使用 Gemini 應用程式，也請參閱[目前誰能使用][docs-gemini-who]。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="授權頁面的螢幕截圖，標題為：Let this client control this PC?（要讓這個用戶端控制這台電腦嗎？）。左側是提出要求的對象、你允許的事項，以及一則警告：除非這台電腦以嚴格核准模式執行，否則核准提示為關閉。右側是配對碼欄位，以及 Allow connection 和 Deny 按鈕。">
  </picture>
  <br><sub>遠端用戶端在你的瀏覽器中開啟的授權頁面。真實頁面，示範資料：用戶端名稱和它的位址都是預留位置。</sub>
</p>

## 連接你的 AI 用戶端

伺服器本身（stdio、搭配 OAuth 和配對的 HTTP、`observe`、`type`、`click`、`--strict-approvals`、緊急停止）已於 **2026-12-07 在 Windows 11 Build 26200 上完成端到端實機驗證**。各用戶端的設定項目，不論是由 `connect` 寫入還是手動加入，都**依廠商文件整理**（2026-12-07 查核），尚待實際執行的回報。[回報你的結果][docs-report]。

| 用戶端及其指南 | 本機（stdio） | 遠端（HTTPS + OAuth） |
|---|---|---|
| [Claude Code][docs-claude-code] | 是 | 是 |
| [Claude Desktop 和 claude.ai][docs-claude-desktop] | 是（Claude Desktop） | 是（自訂連接器） |
| [Cursor][docs-cursor] | 是 | 是 |
| [搭配 GitHub Copilot 的 VS Code][docs-vscode] | 是 | 是（登入流程未經核實） |
| [Codex CLI 和 ChatGPT 桌面版][docs-codex] | 是 | 是 |
| [Gemini CLI][docs-gemini-cli] | 是 | 是 |
| [Antigravity][docs-antigravity] | 是 | 是 |
| [Cline][docs-cline] | 是 | 是（登入流程未經核實） |
| [Gemini 應用程式][docs-gemini-app] | 否 | 是，僅限[符合資格的帳戶][docs-gemini-who] |
| [Devin Desktop（前身為 Windsurf）][docs-devin] | 尚無設定片段 | 尚無設定片段 |
| [其他任何 MCP 用戶端][docs-other] | 通用指令 | 通用端點 |

表中從 Claude Code 到 Cline 的用戶端，都可以用 `deskuse.exe connect` 設定好本機連線。DeskUse 單獨執行時，也可以在主控台的 **Connect** 檢視按一下按鈕完成。程式搬到別的位置之後，請重新連接一次。

其他本機用戶端，或想要手動設定時：大多數用戶端只要在 MCP 設定檔中加入下面這段；[例外情況與 Windows 路徑規則][docs-clients]。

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

## 功能

| 類別 | AI 可以要求的事 | 須知 |
|---|---|---|
| **看** | 附編號元素的螢幕截圖（`observe`）、依控制項上的文字尋找控制項（`find`）、讀取視窗文字（`read`）、放大一小塊區域（`zoom`）、視窗清單 | 螢幕截圖最多為前景視窗或目標視窗的 120 個元素編號；`find` 不受這個數量限制。應用程式提供的控制項很少時，Windows OCR 可離線補充，支援你已安裝的語言。桌面必須處於解除鎖定狀態。 |
| **動作** | 對控制項點選、輸入、捲動、拖曳或停放指標，控制項可用其上的文字、編號或座標指定；只用一次呼叫就選取選單中的項目（`menu: "File > Export as PDF"`）；用 `type` 選取下拉式清單的選項、填寫日期或設定滑桿；快速鍵、視窗、剪貼簿（文字和檔案）、啟動應用程式 | `role`、`near`（「Invoice 42」旁邊的「Delete」）和 `nth` 用來區分相似的控制項。會先嘗試 UI Automation，因此許多操作不會移動你的滑鼠指標。在背景也能選取選單項目，傳統程式也一樣。 |
| **在背景工作** | 使用排在你的視窗後面的視窗（`background: true`），你照常在另一個視窗裡工作，滑鼠、鍵盤和焦點都留給你 | 在提示詞中寫出視窗名稱和「在背景」，或在設定中把它設為預設。這時你的輸入不會讓 AI 暫停，但停止用的快速鍵仍然有效。拖曳和按右鍵需要視窗在最前面；被其他視窗完全遮住的瀏覽器會停止更新畫面。[指南][docs-background]。 |
| **等待與重複** | 等某個控制項、某個視窗、下載完成或畫面靜止；一次 `batch` 最多執行 50 個步驟；把這些步驟存成配方（recipe） | 時限內沒有等到，以 `TIMEOUT` 結束。配方不接受元素編號、螢幕截圖座標和 Chrome 頁面中的步驟，也不接受看起來像機密資料的文字。在主控台的 **Recipes** 檢視中，你可以自行查看、執行和刪除配方，不需要 AI。 |
| **指給你看、請你接手** | 指出螢幕上的位置（`point`）、在狀態條顯示一行訊息（`notify`）、遇到密碼或 CAPTCHA 時交給你（`request_human`） | `point` 不會點選任何東西。`request_human` 之後，只有你交還控制權，AI 才會繼續。 |
| **Shell** | PowerShell、`pwsh` 和 `cmd` 工作階段 | 以你的 Windows 帳戶權限執行。 |
| **檔案** | 列出、讀取、寫入、編輯、搜尋 | 檔案工具會拒絕寫入 `C:\Windows`、`C:\Program Files` 和另外四個系統資料夾底下的位置；這條規則不涵蓋 shell 指令。 |
| **文件** | 讀取 Excel、Word、PDF 文字和 CSV；寫入 `.xlsx` 和 `.docx` | 不需要 Office。寫入時若已有同名檔案，會直接取代，不會詢問；不能就地編輯，也不能讀取掃描的 PDF。 |
| **瀏覽器** | 在 Chrome 中列出分頁、開啟網址、讀取頁面文字 | 只適用於你以偵錯連接埠啟動的 Chrome，而 Chrome 136 以後的版本只會為獨立的設定檔開啟該連接埠：不是你平常使用的 Chrome（要用平常的 Chrome，請看下一列）。未經測試。[指南][docs-chrome]。 |
| **你的 Chrome** | 在你平常使用、已登入的 Chrome 中，於背景開啟、讀取、點選、輸入、填寫表單並擷取螢幕截圖 | 需要 DeskUse 擴充功能（2.1.0 或更新版本）：在你執行 `deskuse.exe chrome-install` 並在 Chrome 中載入擴充功能（「開發人員模式」、「載入未封裝項目」）之前，預設為關閉。只在「DeskUse」分頁群組的分頁中運作；網路銀行、支付和加密貨幣交易所網站以及密碼欄位一律拒絕；執行 JavaScript 預設關閉，需自行開啟。已在一台電腦上以 Chrome 158 測試。[指南][docs-chrome-ext]。 |

預設情況下，用戶端只會看到一個工具 `deskuse`，所以只要允許一次，就等於允許所有操作，包括 shell 指令。加上 `--full-tools` 時，伺服器會列出 41 個工具：`deskuse` 加上 40 個細分的工具（[參考][docs-tools]）。一個 `batch`（批次步驟）預設會以一張螢幕截圖作結，顯示最後一個步驟的結果；如果只有檔案和指令，就不會傳回截圖。

## 安全性

以下是預設行為（[完整表格][docs-defaults]）。

| AI 做的事 | 預設 | 使用 `--strict-approvals` |
|---|---|---|
| 看螢幕、讀取檔案、在一般視窗中點選和輸入 | 執行 | 執行 |
| 用檔案工具建立、覆寫或編輯檔案；執行不符合任何高風險模式的 shell 指令（執行指令碼、`Copy-Item`、`Invoke-WebRequest`、`git push`） | 執行 | **執行：絕不詢問** |
| 點選「Pay」、「Delete」或「Send」，在終端機中輸入，關閉視窗，執行 `Remove-Item` 或 `taskkill`，啟動不在允許清單中的應用程式 | **不詢問直接執行** | 先詢問你。60 秒內沒有回應即拒絕。 |
| 對密碼管理工具的視窗或 Windows 登入提示動作；點選密碼欄位，或在呼叫指定為目標、或擁有鍵盤焦點的密碼欄位中輸入；執行符合破壞性模式的文字（格式化磁碟機、`diskpart`、刪除陰影複製）；用檔案工具寫入 `C:\Windows` 底下的位置；讀取伺服器自己的機密資料 | 拒絕 | 拒絕 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.webp">
    <img src="assets/readme/console-approval-light.webp" width="830" alt="主控台的螢幕截圖。AI 要求核准在一個資料夾中執行 PowerShell 命令。卡片顯示命令、程式、模型提供的理由、DeskUse 詢問的原因、到要求被拒絕為止的倒數，以及 Allow once、Deny 和 Allow similar for 10 min 按鈕。">
  </picture>
  <br><sub>在主控台中等待核准的高風險命令，只有使用 <code>--strict-approvals</code> 時才會出現。真實頁面，示範資料：命令、資料夾和理由都是預留位置。</sub>
</p>

**安裝前請先了解這些限制**

- **核准提示預設為關閉**。加上 `--strict-approvals` 後，執行高風險操作之前會出現一個 Windows 對話方塊詢問你；伺服器單獨執行時，主控台也會詢問。
- **嚴格核准模式不涵蓋檔案寫入或一般的 shell 指令**。先寫一個指令碼再執行它時，永遠不會針對指令碼的內容詢問。唯一的例外是決定 AI 用戶端啟動哪些程式的檔案。
- **「拒絕」是模式比對過濾器，不是沙箱**。路徑是照字面判讀：`Remove-Item C:\projects\build -Recurse -Force` 會被拒絕，同一個指令改用 `.\build` 則不會。系統資料夾規則只適用於檔案工具，而且有些規則不會檢查 `cmd /c …` 或 `powershell -Command …` 的內部。
- **密碼欄位**：對擁有焦點的密碼欄位使用快速鍵或貼上，不會被檢查。
- **通道預設為 `auto`**。如果不是透過 stdio，而是單獨啟動（即使只是按兩下執行），程式可能把你電腦上一個受 OAuth 保護的端點公開到網際網路上；`--tunnel none` 會讓它只在本機使用。
- **遠端控制軟體**：它送出的輸入不會讓 AI 暫停，除非開啟 `control_guard.count_remote_input`。
- **只支援三種語言**。風險關鍵字和敏感視窗標題只有英文、日文和簡體中文；身分證號碼的遮蔽涵蓋兩種格式（日本的個人編號 My Number、中國大陸的居民身分證號碼）。在其他語言的 Windows 上，大多數按鈕都不符合任何風險關鍵字，所以嚴格核准模式在點選這些按鈕之前不會詢問。
- **螢幕上看得到的任何內容，都會以圖片形式傳送給 AI 用戶端**。密碼管理工具的視窗會被塗黑；沒有任何機制會掃描圖片中的個人資料。
- **Chrome 擴充功能會以你的身分行事**。安裝之後，每一個已連線的 AI 用戶端（包括遠端的）都能在 DeskUse 分頁中，使用你的 Chrome 設定檔已登入的網站。預設情況下，在那裡點選「Pay」或「Send」會和在桌面上一樣，不經詢問直接執行。[它會拒絕什麼][docs-chrome-ext]。
- **提示注入（prompt injection）**。螢幕上、網頁上和檔案中的文字，都可能試圖對模型下指令。伺服器會把螢幕和網頁文字標示為不可信內容提供給用戶端，但檔案內容和 shell 輸出不會標示：這是一種緩解措施，不是保證。

**你會看到什麼**：AI 在桌面上操作時，DeskUse 會畫出它的指標、目標外框、螢幕邊緣的光和狀態條；AI 在背景工作時，只會顯示狀態條。只有狀態條上的按鈕接收點選。AI 的螢幕截圖裡不包含這些疊加顯示的內容。Shell、檔案、文件和瀏覽器操作不會顯示。

**接手操作**：AI 點選、輸入、捲動或拖曳時，你使用滑鼠或鍵盤，它就會暫停。你連續十秒沒有任何輸入（狀態條會倒數），控制權就交還給它（`config.json` 中的 `control_guard.resume_after_idle_sec`；設為 0 可關閉此功能）。如果在接下來的 30 秒內再次打斷它，它會一直等到你按下 Resume。它在背景做的事不會因此暫停，要停下來請直接停止它。

**停止它**：按 **Ctrl+Alt+F12**，或使用主控台中的 Stop（停止），或系統匣中的 Emergency stop（緊急停止）。在這個桌面上使用 DeskUse 的所有應用程式中，AI 都會停止，直到你在主控台、系統匣或狀態條按下 Resume；AI 嘗試繼續時，狀態條會重新出現。如果快速鍵已被其他程式占用，它只在 AI 工作時和之後一分鐘內有效。

**只看不動**：在系統匣選單或主控台中開啟「Look, but do not touch」（即 `config.json` 中的 `control_guard.look_only`）後，AI 能看到螢幕，也能讀取檔案、文件和網頁，但不會變更任何東西：不輸入、不變更視窗、不啟動程式、不執行指令、不寫入檔案，也不操作瀏覽器。

在依賴它之前，請先閱讀：[安全模型][docs-security] · [已知限制][docs-limits] · [SECURITY.md](SECURITY.md) · [威脅模型][docs-threat] · [保持掌控][docs-control] · [哪些資料會離開你的電腦][docs-privacy] · [嚴格核准模式][docs-strict]

## 運作方式

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="圖解。AI 用戶端透過 stdio，或透過 HTTPS 搭配 OAuth，連線到 DeskUse。工具呼叫先通過安全檢查與原則，再送往桌面，或送往 shell、檔案、文件和瀏覽器。結果傳回用戶端。主控台、系統匣和停止快速鍵則留在使用者手上。">
  </picture>
</p>

1. **你的 AI 用戶端呼叫 `deskuse`**：透過 stdio，或透過 HTTPS 搭配 OAuth 權杖。
2. **伺服器先檢查**：緊急停止、你最近的輸入、目標視窗、元素、原則。
3. **要找控制項時**，它先依文字查詢 UI Automation，再用 Windows OCR 在像素中尋找。**要看畫面時**，它會擷取螢幕、塗黑敏感視窗、讀取控制項、必要時加上 OCR 文字，並為每個元素標上編號。
4. **點選時**，它會先嘗試 UI Automation 操作，再來是傳送訊息給控制項，最後才是真實的滑鼠。**輸入時**，它會先點一下欄位，再像用鍵盤那樣逐字輸入。在背景工作時，它既不用你的滑鼠，也不用你的鍵盤。
5. **畫面靜止後回報**：結果、點到了什麼、什麼改變了，以及一張新的螢幕截圖。更多：[運作方式][docs-how]。

在實測用的那台電腦上，觀測一個小視窗耗時 50 到 55 ms（2.1.1 為 460 到 485 ms），觀測 Chrome 裡的一個網頁約 100 ms（2.1.1 為 285 到 320 ms）；畫面靜止後，取得操作後的圖片耗時 28 到 45 ms（2.1.1 為 93 到 102 ms）。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.webp">
    <img src="assets/readme/console-light.webp" width="830" alt="AI 工作時主控台的螢幕截圖。桌面畫面上可以看到 AI 的指標、琥珀色光暈，以及它正在點按的選單項目外的方框。旁邊是最近操作的時間軸和每一步的耗時。頂端的狀態條說明現在正在做什麼，並有 Pause 和 Stop 按鈕。">
  </picture>
  <br><sub>位於 <code>http://127.0.0.1:18765/ui</code> 的主控台，在伺服器單獨執行（而非透過 stdio）時才會顯示。真實頁面，示範資料：應用程式、紀錄項目和耗時都是預留位置，不是實測值。</sub>
</p>

## 與其他專案比較

最後查核日期為 2026-12-03：我們這一欄依據原始碼，另一欄依據該專案自己的 README。「未發現」表示我們在那裡沒看到這項功能，不代表它沒有。[所有項目、更多專案及資料來源][docs-compare]。

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 需要安裝的執行環境 | 無：一個原生 `.exe`；內建通道使用另一個隨附的 `.exe` | Python 3.14+ 和 `uv` |
| 內建公開 HTTPS 位址 | 是，透過隨附的 Tailscale Funnel 附屬程式（sidecar）；需要 Tailscale 帳戶 | 未發現 |
| 有風險的操作前先詢問 | **預設關閉**；`--strict-approvals` 會針對一份高風險操作清單開啟提示 | 每段 AI 控制期間開始前有同意倒數；倒數無人回應時就會開始控制 |
| 遙測 | 原始碼中未發現它自己的遙測（2026-12-03）；隨附的 Tailscale 輔助程式會上傳 Tailscale 的用戶端記錄檔 | 匿名使用資料，預設開啟，可選擇停用 |
| 過往紀錄 | 新專案，首次發行於 2026-12-07 | 自 2025-06 起發行 21 個版本；列於 Claude 的連接器目錄 |

其他專案較強的地方：Windows-MCP 是已站穩腳步的 Windows 伺服器，使用者多得多；如果你想要久經考驗的選擇，而且有 Python，可以從它開始。[Desktop Commander][c-dc] 可以編輯既有的 Excel 和 Word 檔案。[clawdcursor][c-clawdcursor] 和 [agent-desktop][c-agent-desktop] 也能在 macOS 和 Linux 上執行。這四個專案都能透過套件管理工具、registry 或目錄安裝。[Claude Desktop 和 ChatGPT 桌面版應用程式內建][docs-builtin]的 Computer Use 是原廠自家的功能，不需要設定。

## 常見問題

**Gemini 可以控制我的 Windows 電腦嗎？**
可以，透過遠端模式：你的電腦會取得一個受 OAuth 2.1 和配對碼保護的 `*.ts.net/mcp` 位址，在 Gemini 網頁版的 **Settings → Connectors → + Custom** 中新增它（之後網頁和手機都能使用）。Google 說明頁列出的條件是美國、18 歲以上、個人帳戶、開啟 History、英文；截至 2026 年 12 月，部分美國以外的個人帳戶也看得到自訂連接器介面，請以你自己的 Gemini 設定選單為準。透過 Gemini 應用程式本身的完整流程還沒有經過端對端測試。

**我可以看著 AI 操作，同時自己也用電腦嗎？**
可以。它的指標和狀態條會顯示它在桌面上做什麼。請它[在背景工作][docs-background]，它就會使用排在你後面的視窗，滑鼠和鍵盤都留給你。否則你和它共用一組滑鼠和鍵盤：它操作時，你的輸入會讓它暫停；在兩次操作之間，下一次操作要等你停手滿 1.5 秒，大約四秒仍等不到就失敗。[保持掌控][docs-control]。

**AI 每次點選之前都需要螢幕截圖嗎？**
不需要。它可以直接說出控制項的名稱，操作後會拿到一張新的螢幕截圖。沒有名稱的圖示仍然要先截圖。

**會傳送遙測資料嗎？哪些資料會離開我的電腦？**
DeskUse 本身沒有遙測、當機回報或更新檢查（原始碼稽核，2026-12-03）。隨附的 Tailscale 輔助程式（任何不帶 `--stdio` 或 `--tunnel none` 的啟動方式都可能啟動它）會上傳 Tailscale 自己的用戶端記錄檔。AI 觀測到的一切，都會傳送到你所連接的 AI 用戶端。[哪些資料會離開你的電腦][docs-privacy]。

更多：[常見問題][docs-faq] · [疑難排解][docs-troubleshooting]

## 從原始碼建置

Windows 11、Rust 1.89 或更新版本（stable、MSVC 目標）以及 Microsoft C++ Build Tools；只有 Tailscale 輔助程式需要 Go。

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

建置結果是 `target\release\deskuse.exe`；請在它所在的資料夾中，從[快速開始](#快速開始)的步驟 2 繼續。`scripts\build-release.ps1` 會打包出一個和發行版本類似的 zip，但不含授權檔案；授權檔案只有發行工作流程會加入。詳細說明：[從原始碼建置][docs-build]和 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 已知不足

完整清單請見[已知限制][docs-limits]和 [SECURITY.md](SECURITY.md#known-limitations)。最重要的幾項：

- **尚未具備**：安裝程式、在 winget、Scoop 或 MCP Registry 上架（[檔案已準備好](packaging/README.md)，尚未提交）、擴充功能在 Chrome 線上應用程式商店上架、已知的最低 Windows 版本，以及來自不只一台電腦的效能數據。
- **遠端存取**：不強制執行 OAuth 範圍（scope），所以已配對的用戶端可以使用所有操作；權杖以未加密方式儲存；沒有可列出或撤銷已配對用戶端的畫面。
- **隔離**：只有 `host` 模式是完整的，而且 shell 和檔案操作一律在主機上執行。若需要真正的隔離邊界，請[在虛擬機器中執行][docs-vm]，或使用另一個 Windows 帳戶。

變更紀錄：[CHANGELOG.md](CHANGELOG.md)。

## 貢獻、安全性與支援

- **參與貢獻**：[CONTRIBUTING.md](CONTRIBUTING.md) 和[行為準則](CODE_OF_CONDUCT.md)。用戶端相容性回報和介面翻譯最有幫助。
- **回報安全漏洞**：請依照 [SECURITY.md](SECURITY.md) 的說明私下回報，不要開公開的 issue。
- **取得協助**：[SUPPORT.md](SUPPORT.md)、[說明文件][docs] 和 [Discussions][discussions]。

## 社群

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> 本專案認可並支持 [LINUX DO](https://linux.do) 社群。

## 授權與聲明

以 [MIT 授權](LICENSE)釋出。第三方元件列於 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)；隨附的輔助程式內嵌了 Tailscale 的 `tsnet` 程式庫。編號標記採用 Set-of-Mark 提示技術。

**DeskUse 是獨立的開源專案，與 Google 沒有任何關聯，也未獲 Google 背書或贊助**。Gemini 是 Google LLC 的商標。Windows 是 Microsoft 的商標。所有其他產品名稱均為其各自擁有者的商標，在此僅用於說明相容性。

[releases]: https://github.com/huuufu/deskuse/releases
[discussions]: https://github.com/huuufu/deskuse/discussions
[docs]: https://huuufu.github.io/deskuse/
[docs-quickstart]: https://huuufu.github.io/deskuse/start/quickstart/
[docs-verify]: https://huuufu.github.io/deskuse/start/install/#verify-the-download
[docs-smartscreen]: https://huuufu.github.io/deskuse/help/smartscreen/
[docs-remote]: https://huuufu.github.io/deskuse/guides/remote-access/
[docs-strict]: https://huuufu.github.io/deskuse/guides/strict-approvals/
[docs-background]: https://huuufu.github.io/deskuse/guides/work-in-background/
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
[docs-connect]: https://huuufu.github.io/deskuse/clients/#with-one-command
[docs-stdio-limits]: https://huuufu.github.io/deskuse/clients/#limits-of-stdio-mode
[docs-report]: https://huuufu.github.io/deskuse/clients/#report-your-result
[docs-claude-code]: https://huuufu.github.io/deskuse/clients/claude-code/
[docs-claude-desktop]: https://huuufu.github.io/deskuse/clients/claude-desktop/
[docs-cursor]: https://huuufu.github.io/deskuse/clients/cursor/
[docs-vscode]: https://huuufu.github.io/deskuse/clients/vscode-copilot/
[docs-codex]: https://huuufu.github.io/deskuse/clients/codex/
[docs-gemini-cli]: https://huuufu.github.io/deskuse/clients/gemini-cli/
[docs-antigravity]: https://huuufu.github.io/deskuse/clients/antigravity/
[docs-cline]: https://huuufu.github.io/deskuse/clients/cline/
[docs-devin]: https://huuufu.github.io/deskuse/clients/devin-desktop/
[docs-other]: https://huuufu.github.io/deskuse/clients/other-clients/
[docs-gemini-app]: https://huuufu.github.io/deskuse/clients/gemini-app/
[docs-gemini-who]: https://huuufu.github.io/deskuse/clients/gemini-app/#who-can-use-this-today
[docs-tools]: https://huuufu.github.io/deskuse/reference/tools/
[docs-defaults]: https://huuufu.github.io/deskuse/concepts/security-model/#what-runs-without-asking
[docs-security]: https://huuufu.github.io/deskuse/concepts/security-model/
[docs-threat]: https://huuufu.github.io/deskuse/concepts/threat-model/
[docs-control]: https://huuufu.github.io/deskuse/concepts/human-control/
[docs-privacy]: https://huuufu.github.io/deskuse/concepts/privacy/
[docs-how]: https://huuufu.github.io/deskuse/concepts/how-it-works/
[docs-compare]: https://huuufu.github.io/deskuse/compare/
[docs-builtin]: https://huuufu.github.io/deskuse/compare/built-in-computer-use/
[docs-faq]: https://huuufu.github.io/deskuse/help/faq/
[docs-troubleshooting]: https://huuufu.github.io/deskuse/help/troubleshooting/
[docs-limits]: https://huuufu.github.io/deskuse/help/known-limitations/
[c-windows-mcp]: https://github.com/CursorTouch/Windows-MCP
[c-clawdcursor]: https://github.com/AmrDab/clawdcursor
[c-dc]: https://github.com/wonderwhy-er/DesktopCommanderMCP
[c-agent-desktop]: https://github.com/vercel-labs/agent-desktop
