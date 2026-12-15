<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>讓 Gemini、Claude、ChatGPT 或任何 MCP 用戶端操作你的 Windows 電腦——支援網頁、手機與本機。</b><br>
  Google 官方 Gemini Computer Use 僅支援 Mac。DeskUse 以單一原生 Rust <code>.exe</code>（免安裝 Python 或 Node.js），讓 Gemini 網頁/手機版、claude.ai、ChatGPT，以及 Claude Code、Cursor、Codex 安全操控 Windows。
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
  <img src="assets/readme/demo.gif" width="830" alt="Windows 11 實機錄影：DeskUse 完成 OAuth 2.1 PKCE 配對、UIA + Set-of-Mark 辨識、輸入與無游標存檔、原生核准對話框攔截高風險 Delete File 按鈕，以及緊急停止。">
  <br><sub><b>Windows 11 實機錄影：</b>OAuth 2.1 PKCE 配對 &rarr; UIA + Set-of-Mark <code>observe</code> &rarr; 輸入與無游標 UIA <code>click</code> 存檔 &rarr; 原生核准對話框攔截高風險 <code>Delete File</code> &rarr; 緊急停止。</sub>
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

DeskUse 是開源的**用於 Computer Use（讓 AI 操作電腦）的 Windows MCP 伺服器**。透過 MCP（AI 應用程式呼叫工具所用的協定），AI 用戶端可以看見你的螢幕（一張每個按鈕和欄位都標上編號的螢幕截圖）、點選和輸入、執行 shell 指令、處理檔案，以及讀取 Excel、Word 和 PDF 文件。它是原生程式，不必安裝 Python 或 Node.js。

同一台電腦上的程式設計代理（例如 Claude Code、Cursor 和 Codex）會透過 stdio 啟動它：不需要帳戶、不需要通道，也不開放連接埠。雲端應用程式（例如 Gemini 應用程式和 claude.ai）則透過 HTTPS 搭配 OAuth 2.1 連線到它。主控台（Console）、系統匣、對話方塊和[說明文件][docs]提供英文、簡體中文和日文，Chrome 擴充功能則提供本 README 所列的八種語言；模型讀取的內容只有英文。

## 快速開始

> [!IMPORTANT]
> 核准提示**預設為關閉**：AI 會在你真正的電腦上不經詢問直接行動，並擁有你 Windows 帳戶的權限。請先閱讀[安全性](#安全性)，並使用一台可以放心實驗的電腦或虛擬機器。

以下步驟針對同一台電腦上的 Claude Code：不需要通道，也不需要帳戶。本專案在 Windows 11 上開發；Windows 10 未經測試。

**1. 下載並解壓縮**。從 [Releases 頁面][releases]取得 Windows 版 zip，[驗證總和檢查碼][docs-verify]，再解壓縮到資料夾，例如 `C:\Tools\deskuse`。如果 Releases 頁面是空的，表示第一個發行版本還沒推出：請改為[從原始碼建置](#從原始碼建置)。

<a href="https://huuufu.github.io/deskuse/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> 執行檔尚未經過程式碼簽署，因此第一次執行時，Windows SmartScreen 會發出警告：[會發生什麼事][docs-smartscreen]。

**2. 檢查你的電腦**。`doctor` 會輸出一份 JSON 報告，不會變更任何東西；`winrt_ocr_available` 應該是 `true`。

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. 加入 Claude Code**。在命令提示字元（`cmd`）中，把這四行原封不動地貼上；如果你用的是其他資料夾，請把路徑換成你自己的資料夾：

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

之所以用命令提示字元，是因為只有在那裡 `^` 才能延續到下一行，而且 `--` 會原樣傳遞下去；`--` 之後的所有內容，就是 Claude Code 要執行的命令。

**4. 確認設定**。`claude mcp get deskuse` 必須顯示引數 `serve --stdio`，而在 Claude Code 中執行 `/mcp` 時，應該會列出 `deskuse` 並顯示為已連線（這是依 Claude Code 的文件預期的結果；還沒有人記錄過這次執行）。

**5. 先試一個安全的任務**。請它執行 `List my open windows and describe the screen. Do not click anything.` 然後試個小任務：`Open Notepad and type "Hello from my AI client".`

**Ctrl+Alt+F12** 可停止一切。以這種方式（stdio）啟動時，伺服器不會開放網路連接埠、不會啟動通道，也沒有主控台：沒有核准提示，停止之後要從用戶端重新啟動它。[stdio 模式的限制][docs-stdio-limits] · [完整步驟][docs-quickstart]

**改從雲端應用程式連線**（Gemini 應用程式、claude.ai、ChatGPT 桌面版）：伺服器單獨執行，隨附的輔助程式會讓你的電腦取得公開的 `*.ts.net` 位址（需要 Tailscale 帳戶），而每個新的用戶端，都要用只顯示在你電腦上的 6 位數配對碼來核准。請先閱讀[遠端存取][docs-remote]；若使用 Gemini 應用程式，也請參閱[目前誰能使用][docs-gemini-who]。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="授權頁面的螢幕截圖，標題為：Let this client control this PC?（要讓這個用戶端控制這台電腦嗎？）。左側：提出要求的是誰，用戶端名稱標示為未經驗證，以及它要返回的位址；你允許的事項（看見螢幕、使用滑鼠和鍵盤、執行 shell 指令及變更檔案）；以及一則警告：除非這台電腦以嚴格核准模式執行，否則核准提示為關閉。右側：配對碼欄位、一則只有在這個連線是你自己發起時才繼續的警告，以及 Allow connection 和 Deny 按鈕。">
  </picture>
  <br><sub>遠端用戶端在你的瀏覽器中開啟的授權頁面。真實頁面，示範資料：用戶端名稱和它的位址都是預留位置。</sub>
</p>

## 連接你的 AI 用戶端

每一列都是**推導而來，未經測試**：依據廠商的文件（2026-12-03 查核）和伺服器的原始碼整理而成，沒有記錄下來的端對端執行。[回報你的結果][docs-report]。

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

大多數本機用戶端只要在 MCP 設定檔中加入下面這段；[例外情況與 Windows 路徑規則][docs-clients]。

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
| **看** | 附編號元素的螢幕截圖；視窗清單 | UI Automation（Windows 的 UI 自動化介面）會讀取前景視窗或目標視窗，最多 120 個元素。應用程式提供的元素很少時，Windows OCR 會補上文字行，離線進行，支援你已安裝的語言。桌面必須處於解除鎖定狀態。 |
| **動作** | 點選、輸入、快速鍵、捲動、拖曳、視窗、剪貼簿、啟動應用程式 | 會先嘗試 UI Automation，因此許多操作不會移動你的滑鼠指標。 |
| **Shell** | PowerShell、`pwsh` 和 `cmd` 工作階段 | 以你的 Windows 帳戶權限執行。 |
| **檔案** | 列出、讀取、寫入、編輯、搜尋 | 檔案工具會拒絕寫入 `C:\Windows`、`C:\Program Files` 和另外四個系統資料夾底下的位置；這條規則不涵蓋 shell 指令。 |
| **文件** | 讀取 Excel、Word、PDF 文字和 CSV；寫入 `.xlsx` 和 `.docx` | 不需要 Office。寫入時若已有同名檔案，會直接取代，不會詢問；不能就地編輯，也不能讀取掃描的 PDF。 |
| **瀏覽器** | 在 Chrome 中列出分頁、開啟網址、讀取頁面文字 | 只適用於你以偵錯連接埠啟動的 Chrome，而 Chrome 136 以後的版本只會為獨立的設定檔開啟該連接埠：不是你平常使用的 Chrome（要用平常的 Chrome，請看下一列）。未經測試。[指南][docs-chrome]。 |
| **你的 Chrome** | 在你平常使用、已登入的 Chrome 中，於背景開啟、讀取、點選、輸入、填寫表單並擷取螢幕截圖 | 需要 DeskUse 擴充功能（2.1.0 或更新版本）：在你執行 `deskuse.exe chrome-install` 並在 Chrome 中載入擴充功能（「開發人員模式」、「載入未封裝項目」）之前，預設為關閉。只在「DeskUse」分頁群組的分頁中運作；網路銀行、支付和加密貨幣交易所網站以及密碼欄位一律拒絕；執行 JavaScript 預設關閉，需自行開啟。已在一台電腦上以 Chrome 158 測試。[指南][docs-chrome-ext]。 |

預設情況下，用戶端只會看到一個工具 `deskuse`，所以只要允許一次，就等於允許所有操作，包括 shell 指令。加上 `--full-tools` 時，伺服器會列出 35 個工具：`deskuse` 加上 34 個細分的工具（[參考][docs-tools]）。一個 `batch`（批次步驟）預設會以一張螢幕截圖和前景視窗的標題作結，即使其中沒有任何步驟動到螢幕也一樣。

## 安全性

會移動你滑鼠的工具，應該自己把它會做什麼說清楚。以下是預設行為（[完整表格][docs-defaults]）。

| AI 做的事 | 預設 | 使用 `--strict-approvals` |
|---|---|---|
| 看螢幕、讀取檔案、在一般視窗中點選和輸入 | 執行 | 執行 |
| 用檔案工具建立、覆寫或編輯檔案；執行不符合任何高風險模式的 shell 指令（執行指令碼、`Copy-Item`、`Invoke-WebRequest`、`git push`） | 執行 | **執行：絕不詢問** |
| 點選「Pay」、「Delete」或「Send」，在終端機中輸入，關閉視窗，執行 `Remove-Item` 或 `taskkill`，啟動不在允許清單中的應用程式 | **不詢問直接執行** | 先詢問你。60 秒內沒有回應即拒絕。 |
| 對密碼管理工具的視窗或 Windows 登入提示動作；點選密碼欄位，或在呼叫指定為目標、或擁有鍵盤焦點的密碼欄位中輸入；執行符合破壞性模式的文字（格式化磁碟機、`diskpart`、刪除陰影複製）；用檔案工具寫入 `C:\Windows` 底下的位置；讀取伺服器自己的機密資料 | 拒絕 | 拒絕 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="主控台在某個操作等待核准時的螢幕截圖。Control status：AI in control，附 Pause AI 和 Emergency stop 按鈕。下方是一張標題為 Waiting for your approval 的卡片：操作內容（關閉視窗）、工具、程式、規則和視窗、模型提供的理由、到操作被拒絕為止的倒數，以及 Allow once、Allow similar for 10 min 和 Deny 按鈕。接著是三張狀態卡片：Reachable from、AI client，以及 Approval prompts: On。">
  </picture>
  <br><sub>在主控台中等待核准的高風險操作，只有使用 <code>--strict-approvals</code> 時才會出現。真實頁面，示範資料：要求內容、用戶端和視窗都是預留位置。</sub>
</p>

**安裝前請先了解這些限制**

- **核准提示預設為關閉**。要開啟它，需要 `--strict-approvals`，而且伺服器必須單獨執行：透過 stdio 時沒有任何地方能顯示提問，所以高風險操作會在 60 秒後被拒絕。
- **嚴格核准模式從不涵蓋檔案寫入或一般的 shell 指令**。先寫一個指令碼再執行它時，永遠不會針對指令碼的內容詢問。
- **「拒絕」是模式比對過濾器，不是沙箱**。路徑是照字面判讀：`Remove-Item C:\projects\build -Recurse -Force` 會被拒絕，同一個指令改用 `.\build` 則不會。系統資料夾規則只適用於檔案工具，而且有些規則不會檢查 `cmd /c …` 或 `powershell -Command …` 的內部。
- **密碼欄位**：對擁有焦點的密碼欄位使用快速鍵或貼上，不會被檢查。
- **通道預設為 `auto`**。如果不是透過 stdio，而是單獨啟動（即使只是按兩下執行），程式可能把你電腦上一個受 OAuth 保護的端點公開到網際網路上；`--tunnel none` 會讓它只在本機使用。
- **只支援三種語言**。風險關鍵字和敏感視窗標題只有英文、日文和簡體中文，身分證號碼的遮蔽也只涵蓋兩種格式（日本的個人編號 My Number、中國大陸的居民身分證號碼）。在其他語言的 Windows 上，大多數以該語言標示的按鈕都不符合任何風險關鍵字，所以嚴格核准模式在點選這些按鈕之前不會詢問。
- **螢幕上看得到的任何內容，都會以圖片形式傳送給 AI 用戶端**。密碼管理工具的視窗會被塗黑；沒有任何機制會掃描圖片中的個人資料。
- **Chrome 擴充功能會以你的身分行事**。安裝之後，每一個已連線的 AI 用戶端（包括遠端的）都能在 DeskUse 分頁中，使用你的 Chrome 設定檔已登入的網站。預設情況下，在那裡點選「Pay」或「Send」會和在桌面上一樣，不經詢問直接執行。[它會拒絕什麼][docs-chrome-ext]。
- **提示注入（prompt injection）**。螢幕上、網頁上和檔案中的文字，都可能試圖對模型下指令。伺服器會把螢幕和網頁文字標示為不可信內容提供給用戶端，但檔案內容和 shell 輸出不會標示：這是一種緩解措施，不是保證。

**停止它**：按 **Ctrl+Alt+F12**，或使用主控台或系統匣中的 Emergency stop（緊急停止）。所有動作都會停止，直到你在那裡恢復為止（透過 stdio 時，請從用戶端重新啟動伺服器）。如果快速鍵已被其他程式占用，只有按鈕有效。**接手操作**：在 AI 傳送輸入時使用你的滑鼠或鍵盤，它就會暫停，直到你恢復為止。

在依賴它之前，請先閱讀：[安全模型][docs-security] · [已知限制][docs-limits] · [SECURITY.md](SECURITY.md) · [威脅模型][docs-threat] · [保持掌控][docs-control] · [哪些資料會離開你的電腦][docs-privacy] · [嚴格核准模式][docs-strict]

## 運作方式

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="圖解。AI 用戶端透過 stdio，或透過 HTTPS 搭配 OAuth，連線到 DeskUse。在內部，工具呼叫先通過安全檢查與原則，再送往桌面（觀測與操作），或送往 shell、檔案、文件和瀏覽器。結果傳回用戶端。主控台、系統匣和停止快速鍵則留在使用者手上。">
  </picture>
</p>

1. **你的 AI 用戶端呼叫 `deskuse`**：透過 stdio，或透過 HTTPS 搭配 OAuth 權杖。
2. **伺服器先檢查**：緊急停止、你最近的輸入、目標視窗、元素、原則。
3. **要看畫面時**，它會擷取螢幕、塗黑敏感視窗、讀取 UI Automation 樹狀結構、必要時加上 OCR 文字，並為每個元素標上編號。
4. **要動作時**，它會先嘗試 UI Automation 操作，再來是傳送訊息給控制項，最後才是真實的滑鼠和鍵盤輸入。
5. **最後回報**結果，並附上一張新的螢幕截圖。更多：[運作方式][docs-how]。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="主控台的螢幕截圖。Control status：Ready，附 Pause AI 和 Emergency stop 按鈕，以及快速鍵 Ctrl+Alt+F12。三張狀態卡片：Reachable from：The internet；AI client：Active；Approval prompts：Off，並附註說明高風險操作會不經詢問直接執行。下方：Connect an AI client，有一個預留位置的 MCP 位址、一組配對碼，以及 Remote app、Gemini app 和 Agent on this PC 分頁；Latest observation，顯示一張示範用的範例圖片；以及 Activity，列出工具呼叫及其結果。">
  </picture>
  <br><sub>位於 <code>http://127.0.0.1:18765/ui</code> 的主控台，在伺服器單獨執行（而非透過 stdio）時才會顯示。真實頁面，示範資料：位址、配對碼、觀測圖片以及每一筆紀錄和耗時都是預留位置，不是實測值。</sub>
</p>

## 與其他專案比較

最後查核日期為 2026-12-03：我們這一欄依據原始碼，另一欄依據該專案自己的 README。「未發現」表示我們在那裡沒看到這項功能，不代表它沒有。[所有項目、更多專案及資料來源][docs-compare]。

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 需要安裝的執行環境 | 無：一個原生 `.exe`；內建通道使用另一個隨附的 `.exe` | Python 3.14+ 和 `uv` |
| 內建公開 HTTPS 位址 | 是，透過隨附的 Tailscale Funnel 附屬程式（sidecar）；需要 Tailscale 帳戶 | 未發現 |
| 有風險的操作前先詢問 | **預設關閉**；`--strict-approvals` 會針對一份高風險操作清單開啟提示（僅限 HTTP 模式） | 每段 AI 控制期間開始前有同意倒數；倒數無人回應時就會開始控制 |
| 遙測 | 原始碼中未發現它自己的遙測（2026-12-03）；隨附的 Tailscale 輔助程式只要在執行，就會上傳 Tailscale 的用戶端記錄檔 | 匿名使用資料，預設開啟，可選擇停用 |
| 過往紀錄 | 新專案，尚無發行紀錄 | 自 2025-06 起發行 21 個版本；列於 Claude 的連接器目錄 |

其他專案較強的地方：Windows-MCP 是已站穩腳步的 Windows 伺服器，使用者多得多，所以如果你想要久經考驗的選擇，而且有 Python，可以從它開始。[Desktop Commander][c-dc] 可以編輯既有的 Excel 和 Word 檔案。[clawdcursor][c-clawdcursor] 和 [agent-desktop][c-agent-desktop] 也能在 macOS 和 Linux 上執行。這四個專案都能透過套件管理工具、registry 或目錄安裝；DeskUse 則要手動下載未簽署的執行檔。[Claude Desktop 和 ChatGPT 桌面版應用程式內建][docs-builtin]的 Computer Use 是原廠自家的功能，不需要設定。

## 常見問題

**Gemini 可以控制我的 Windows 電腦嗎？**
遠端模式正是為此而設計，但有兩個條件。Google 只讓部分帳戶在 Gemini 應用程式中新增自訂應用程式：位於美國、年滿 18 歲、使用個人 Google 帳戶、已開啟記錄功能（History）並以英文使用 Gemini 的使用者。此外，這個流程還沒有經過端對端測試。Google 自家在 Gemini 應用程式中的「Computer Use」只支援 Mac。

**會傳送遙測資料嗎？哪些資料會離開我的電腦？**
DeskUse 本身沒有遙測、當機回報或更新檢查（原始碼稽核，2026-12-03）。隨附的 Tailscale 輔助程式（任何不帶 `--stdio` 或 `--tunnel none` 的啟動方式都可能啟動它）會連線到 Tailscale，並上傳 Tailscale 自己的用戶端記錄檔。AI 觀測到的一切，都會傳送到你所連接的 AI 用戶端。[哪些資料會離開你的電腦][docs-privacy]。

**這是 Google 的產品嗎？**
不是。DeskUse 是獨立的開源專案，與 Google 沒有任何關聯。

更多：[常見問題][docs-faq] · [疑難排解][docs-troubleshooting]

## 從原始碼建置

Windows 11、Rust 1.89 或更新版本（stable、MSVC 目標）以及 Microsoft C++ Build Tools；只有 Tailscale 輔助程式需要 Go。

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

建置結果是 `target\release\deskuse.exe`；在[快速開始](#快速開始)中，凡是出現 `C:\Tools\deskuse` 的地方，請改用那個 `target\release` 資料夾的完整路徑。`scripts\build-release.ps1` 會打包出一個和發行版本類似的 zip，但不含授權檔案；授權檔案只有發行工作流程會加入。詳細說明：[從原始碼建置][docs-build]和 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 已知不足

完整清單請見[已知限制][docs-limits]和 [SECURITY.md](SECURITY.md#known-limitations)。最重要的幾項：

- **尚未具備**：安裝程式、在 winget、Scoop 或 MCP Registry 上架（[檔案已準備好](packaging/README.md)，尚未提交）、擴充功能在 Chrome 線上應用程式商店上架、已知的最低 Windows 版本，以及任何效能測量。
- **遠端存取**：不強制執行 OAuth 範圍（scope），所以已配對的用戶端可以使用所有操作；權杖以未加密方式儲存；沒有可列出或撤銷已配對用戶端的畫面。
- **隔離**：只有 `host` 模式是完整的，而且 shell 和檔案操作一律在主機上執行。若需要真正的隔離邊界，請[在虛擬機器中執行][docs-vm]，或使用另一個 Windows 帳戶。

變更紀錄：[CHANGELOG.md](CHANGELOG.md)。

## 貢獻、安全性與支援

- **參與貢獻**：[CONTRIBUTING.md](CONTRIBUTING.md) 和[行為準則](CODE_OF_CONDUCT.md)。用戶端相容性回報和介面翻譯最有幫助。
- **回報安全漏洞**：請依照 [SECURITY.md](SECURITY.md) 的說明私下回報，不要開公開的 issue。
- **取得協助**：[SUPPORT.md](SUPPORT.md)、[說明文件][docs] 和 [Discussions][discussions]。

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
[docs-chrome]: https://huuufu.github.io/deskuse/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/clients/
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
