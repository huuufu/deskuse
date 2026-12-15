<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Gemini・Claude・ChatGPT やあらゆる MCP クライアントから Windows パソコンを操作 — Web・スマホ・ローカル対応。</b><br>
  Google 公式の Gemini Computer Use は現在 Mac 専用です。DeskUse は Python も Node.js も不要な単一の Rust 製 <code>.exe</code> で、Gemini（Web・スマホ）、claude.ai、ChatGPT、さらに Claude Code・Cursor・Codex から Windows デスクトップを安全に操作できるようにします。
</p>

<p align="center">
  <b>現状：</b>コアの stdio および HTTP/OAuth フローは 2026-12-07 に Windows 11 で実機検証済みです。各サードパーティクライアントの設定例はベンダー文書に基づきます。バイナリはまだコード署名されていません。<br>
  Google とは提携・関係のない、独立したオープンソースプロジェクトです。
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue"></a>
  <img alt="Platform: Windows" src="https://img.shields.io/badge/platform-Windows-0078D4">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <img alt="Zero Python / Node" src="https://img.shields.io/badge/runtime-Zero%20Python%20%2F%20Node-10b981">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文</a> · <b>日本語</b> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.de.md">Deutsch</a>
</p>

<p align="center">
  <img src="assets/readme/demo.gif" width="830" alt="Windows 11 での実機録画：DeskUse による OAuth 2.1 PKCE ペアリング、UIA + Set-of-Mark 観測、入力とカーソルレス保存、高リスクな Delete File ボタンの Windows ネイティブ承認ダイアログによるブロック、緊急停止。">
  <br><sub><b>Windows 11 実機録画（モックではありません）：</b>OAuth 2.1 PKCE ペアリング &rarr; UIA + Set-of-Mark <code>observe</code> &rarr; 入力とカーソルレス UIA <code>click</code> 保存 &rarr; 高リスクな <code>Delete File</code> を Windows ネイティブ承認ダイアログでブロック &rarr; 緊急停止。</sub>
</p>

<p align="center">
  <a href="#クイックスタート">クイックスタート</a> ·
  <a href="#ai-クライアントを接続する">クライアント</a> ·
  <a href="#安全性">安全性</a> ·
  <a href="#しくみ">しくみ</a> ·
  <a href="#ほかの方法との比較">比較</a> ·
  <a href="#よくある質問">よくある質問</a> ·
  <a href="https://huuufu.github.io/deskuse/ja/">ドキュメント</a>
</p>

## DeskUse とは

DeskUse は、**Gemini（Web・スマホアプリ）**や **claude.ai**、**ChatGPT** などのクラウド型 AI クライアントから Windows パソコンを安全に操作するために生まれたオープンソースの **Windows Computer Use MCP サーバー**です。同時に、**Claude Code**・**Cursor**・**Codex**・**VS Code** などのローカル開発エージェントからも、stdio 経由で依存関係ゼロのまま利用できます。

- **Windows の空白を埋める設計（2026-12）：** Google 公式の Gemini Computer Use は Mac 専用。Claude / ChatGPT デスクトップ内蔵機能は前面カーソルを専有し、Claude Code CLI には GUI 操作が内蔵されておらず、Windows-MCP は Python 3.14+ と `uv` を要します。
- **単一のネイティブ Rust 製 `.exe`：** Python も Node.js も不要。同梱の `deskuse-tsfunnel.exe` で `*.ts.net` の公開 HTTPS アドレスを発行し、OAuth 2.1（60 秒のリフレッシュトークン冪等猶予付き）と 6 桁ペアリングコードで保護します。
- **UIA 優先＋オフライン OCR フォールバック：** 可能な限り Windows UI Automation（`ValuePattern` / `InvokePattern`）でカーソルを奪わずに操作し、Set-of-Mark 番号付き画像と構造化 UI/OCR テキストを返すため、画像ブロックを取り除くリモートクライアントでも動作を継続できます。
- **3 言語 UI：** コンソール、トレイ、ネイティブダイアログ、[ドキュメント][docs]は英語・簡体字中国語・日本語に対応し、Chrome 拡張機能はこの README に並ぶ 8 言語に対応。モデルが読む内容は英語です。

## クイックスタート

> [!IMPORTANT]
> 承認プロンプトは**既定で無効**です。AI はあなたに確認せず、あなたの Windows アカウントの権限で、実際のパソコンを操作します。先に[安全性](#安全性)を読み、試しても困らないパソコンか VM で使ってください。

以下は、同じパソコン上の Claude Code で使う手順です。トンネルもアカウントも要りません。Windows 11 で開発しており、Windows 10 は未検証です。

**1. ダウンロードして展開する**。[Releases ページ][releases]から Windows 用の zip を入手し、[チェックサムを検証][docs-verify]してから、`C:\Tools\deskuse` などのフォルダーに展開します。Releases ページが空なら、最初のリリースはまだ公開されていません。代わりに[ソースからビルド](#ソースからビルド)してください。

<a href="https://huuufu.github.io/deskuse/ja/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> バイナリはまだコード署名されていないため、初回の実行時に Windows SmartScreen が警告を表示します。[表示される内容][docs-smartscreen]をご覧ください。

**2. パソコンを確認する**。`doctor` は JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` は `true` になっているはずです。

```powershell
cd C:\Tools\deskuse
.\deskuse.exe doctor
```

**3. Claude Code に追加する**。コマンドプロンプト（`cmd`）に、次の 4 行をそのまま貼り付けます。別のフォルダーに展開した場合は、パスをそのフォルダーに置き換えてください。

```cmd
claude mcp add --transport stdio ^
 --scope user deskuse -- ^
 "C:\Tools\deskuse\deskuse.exe" ^
 serve --stdio
```

コマンドプロンプトを使うのは、`^` で行を継続できるのがコマンドプロンプトだけで、`--` もそのまま渡されるためです。`--` より後ろが、Claude Code が実行するコマンドになります。

**4. 確認する**。`claude mcp get deskuse` の結果で、引数が `serve --stdio` になっている必要があります。また、Claude Code で `/mcp` を実行すると、`deskuse` が接続済みとして表示されるはずです（Claude Code のドキュメントから想定される動作で、この実行はまだだれも記録していません）。

**5. 安全な最初のタスクを試す**。`List my open windows and describe the screen. Do not click anything.` と頼みます。次に、`Open Notepad and type "Hello from my AI client".` のような小さな操作を試します。

**Ctrl+Alt+F12** ですべてが止まります。この方法（stdio）で起動したサーバーは、ネットワークポートを開かず、トンネルも起動せず、コンソールもありません。そのため承認プロンプトは使えず、停止した後はクライアント側でサーバーを再起動します。[stdio モードの制限][docs-stdio-limits] · [詳しい手順][docs-quickstart]

**クラウド上のアプリから使う場合**（Gemini アプリ、claude.ai、ChatGPT デスクトップ）は、サーバーを単独で起動します。同梱のヘルパーがパソコンに `*.ts.net` の公開アドレスを割り当て（Tailscale アカウントが必要）、新しいクライアントは、パソコンにだけ表示される 6 桁のペアリングコードで 1 つずつ承認します。先に[リモートアクセス][docs-remote]をお読みください。Gemini アプリについては、[現在これを使える人][docs-gemini-who]も確認してください。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="認可ページのスクリーンショット。見出しは「このクライアントに、この PC の操作を許可しますか？」。左側には、「接続を求めているクライアント」として、「クライアントの自己申告で、検証されていません」と注記されたクライアント名と「戻り先」のアドレス、「許可する内容」（画面を見る、マウスとキーボードを操作する、シェルコマンドを実行しファイルを変更する）、そしてこの PC が厳格承認モードで動いていないかぎり承認プロンプトはオフであるという警告があります。右側には「ペアリングコード」の入力欄、自分でこの接続を始めた場合にだけ続けるよう求める警告、「接続を許可」と「拒否」のボタンがあります。">
  </picture>
  <br><sub>リモートのクライアントがブラウザーで開く認可ページ。実際のページで、データは撮影用に用意したものです。クライアント名とそのアドレスは仮の値です。</sub>
</p>

## AI クライアントを接続する

サーバーのコア機能（`doctor`、stdio MCP、HTTP + OAuth 2.1 PKCE + 6 桁ペアリング、UIA/Set-of-Mark `observe`、`type`、カーソルレス `click`、`--strict-approvals` ネイティブ承認ダイアログ、緊急停止）は **2026-12-07 に Windows 11 Build 26200 でエンドツーエンド実機検証済み**です。下記のクライアント別設定は**ベンダー文書から導出**（2026-12-07 確認）したものです。試した結果をぜひ[報告][docs-report]してください。

| クライアントとガイド | ローカル（stdio） | リモート（HTTPS + OAuth） |
|---|---|---|
| [Claude Code][docs-claude-code] | 対応 | 対応 |
| [Claude Desktop と claude.ai][docs-claude-desktop] | 対応（Claude Desktop） | 対応（カスタムコネクター） |
| [Cursor][docs-cursor] | 対応 | 対応 |
| [VS Code と GitHub Copilot][docs-vscode] | 対応 | 対応（サインインは未確認） |
| [Codex CLI と ChatGPT デスクトップ][docs-codex] | 対応 | 対応 |
| [Gemini CLI][docs-gemini-cli] | 対応 | 対応 |
| [Antigravity][docs-antigravity] | 対応 | 対応 |
| [Cline][docs-cline] | 対応 | 対応（サインインは未確認） |
| [Gemini アプリ][docs-gemini-app] | 非対応 | 対応（[条件を満たすアカウント][docs-gemini-who]のみ） |
| [Devin Desktop（旧 Windsurf）][docs-devin] | 設定例はまだなし | 設定例はまだなし |
| [その他の MCP クライアント][docs-other] | 汎用のコマンド | 汎用のエンドポイント |

ほとんどのローカルクライアントでは、MCP の設定ファイルに次のブロックを追加します。[例外と Windows でのパスの書き方][docs-clients]も確認してください。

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

## できること

| 分野 | AI が頼めること | 知っておきたいこと |
|---|---|---|
| **見る** | 番号付きの要素を描き込んだスクリーンショット、ウィンドウの一覧 | UI Automation（UI オートメーション）が、前面のウィンドウまたは対象ウィンドウを読み取ります（最大 120 要素）。要素をあまり公開しないアプリでは、Windows の OCR がテキスト行を補います。OCR はオフラインで動き、対応するのはインストール済みの言語です。デスクトップのロックが解除されている必要があります。 |
| **操作する** | クリック、入力、ショートカットキー、スクロール、ドラッグ、ウィンドウの操作、クリップボード、アプリの起動 | まず UI Automation を試すため、多くの操作ではポインターが動きません。 |
| **シェル** | PowerShell、`pwsh`、`cmd` のセッション | あなたの Windows アカウントの権限で実行されます。 |
| **ファイル** | 一覧表示、読み取り、書き込み、編集、検索 | ファイルツールは、`C:\Windows`、`C:\Program Files` とほかの 4 つのシステムフォルダーの下への書き込みを拒否します。このルールはシェルコマンドには適用されません。 |
| **文書** | Excel、Word、PDF（テキスト）、CSV の読み取り。`.xlsx` と `.docx` の書き込み | Office は不要です。同じ名前のファイルがあると、確認せずに置き換えます。既存のファイルをその場で編集することはできず、スキャンした PDF も読み取れません。 |
| **ブラウザー** | Chrome でのタブの一覧表示、アドレスを開く操作、ページのテキストの読み取り | 対象は、デバッグ用のポートを付けて自分で起動した Chrome だけです。Chrome 136 以降はこのポートを別のプロファイルでしか開かないため、普段の Chrome は使えません（普段の Chrome は次の行をご覧ください）。未検証です。[ガイド][docs-chrome]をご覧ください。 |
| **あなたの Chrome** | 普段使っているサインイン済みの Chrome を、バックグラウンドで開く・読む・クリックする・入力する・フォームに記入する・スクリーンショットを撮る | DeskUse 拡張機能（2.1.0 以降）が必要です。初期状態ではオフで、`deskuse.exe chrome-install` を実行し、Chrome に拡張機能を読み込みます（「デベロッパー モード」、「パッケージ化されていない拡張機能を読み込む」）。動作するのは「DeskUse」タブグループのタブだけで、銀行・決済・暗号資産取引所のサイトとパスワード欄は拒否され、JavaScript の実行は自分でオンにしない限りオフのままです。Chrome 158 を使った 1 台のパソコンで検証しました。[ガイド（英語）][docs-chrome-ext]をご覧ください。 |

既定では、クライアントに見えるツールは統合ツール `deskuse` の 1 つだけです。そのため、一度許可すると、シェルコマンドを含むすべてのアクションを許可したことになります。`--full-tools` を付けると、サーバーは 35 個のツール（`deskuse` と 34 個の個別ツール）を一覧に出します（[リファレンス][docs-tools]）。複数の手順をまとめる `batch` は、どの手順も画面に触れない場合でも、既定では最後にスクリーンショットと前面のウィンドウのタイトルを返します。

## 安全性

マウスを動かすツールは、自分の判断で何をするのかを正確に示すべきです。以下が既定の動作です（[表の全体][docs-defaults]）。

| AI が行うこと | 既定 | `--strict-approvals` を付けた場合 |
|---|---|---|
| 画面を見る、ファイルを読む、通常のウィンドウでクリックや入力をする | 実行 | 実行 |
| ファイルツールでファイルを作成・上書き・編集する。高リスクのパターンに一致しないシェルコマンドを実行する（スクリプトの実行、`Copy-Item`、`Invoke-WebRequest`、`git push`） | 実行 | **実行：確認は出ません** |
| 「支払う」「削除」「送信」をクリックする、ターミナルに入力する、ウィンドウを閉じる、`Remove-Item` や `taskkill` を実行する、許可リストにないアプリを起動する | **確認なしで実行** | 先に確認します。60 秒以内に応答がなければ拒否します。 |
| パスワードマネージャーのウィンドウや Windows のサインイン画面を操作する。パスワード欄をクリックする。呼び出しが対象に指定したパスワード欄や、キーボードフォーカスのあるパスワード欄に入力する。破壊的なパターンに一致するテキストを実行する（ドライブのフォーマット、`diskpart`、シャドウコピーの削除）。ファイルツールで `C:\Windows` 以下に書き込む。サーバー自身のシークレットを読む | 拒否 | 拒否 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark.png">
    <img src="assets/readme/console-approval-light.png" width="830" alt="操作が承認を待っているときのコンソールのスクリーンショット。「現在の制御状態」は「AI が操作中」で、「AI を一時停止」と「緊急停止」のボタンがあります。その下にある「あなたの承認を待っています」のカードには、アクション（ウィンドウを閉じる）、ツール、プログラム、ルール、ウィンドウ、「モデルが示した理由」、拒否されるまでのカウントダウン、「今回だけ許可」「同種の操作を 10 分間許可」「拒否」のボタンが並びます。続いて 3 つの状態カード「接続できる範囲」「AI クライアント」「承認プロンプト：オン」があります。">
  </picture>
  <br><sub>コンソールで承認を待つ高リスクの操作。これが表示されるのは <code>--strict-approvals</code> を付けた場合だけです。実際のページで、データは撮影用に用意したものです。リクエスト、クライアント、ウィンドウは仮の値です。</sub>
</p>

**インストールする前に知っておくべき制限**

- **承認プロンプトは既定で無効です**。有効にするには `--strict-approvals` を付け、サーバーを単独で起動する必要があります。stdio では確認を表示する手段がないため、高リスクの操作は 60 秒後に拒否されます。
- **厳格承認モードでも、ファイルの書き込みと通常のシェルコマンドには確認が出ません**。スクリプトを書き出してから実行する場合も、その内容について確認が出ることはありません。
- **「拒否」はパターンによるフィルターで、サンドボックスではありません**。パスは書かれたとおりに読まれます。`Remove-Item C:\projects\build -Recurse -Force` は拒否されますが、同じコマンドでも `.\build` と書けば拒否されません。システムフォルダーのルールが対象にするのはファイルツールだけで、一部のルールは `cmd /c …` や `powershell -Command …` の中までは調べません。
- **パスワード欄**：フォーカスのあるパスワード欄へのショートカットキーや貼り付けはチェックされません。
- **トンネルの既定は `auto` です**。stdio 経由ではなく単独で起動すると、ダブルクリックで起動した場合でも、OAuth で保護されたこのパソコンのエンドポイントがインターネットに公開されることがあります。`--tunnel none` を付けると、ローカルだけで動きます。
- **対応言語は 3 つだけです**。リスクキーワードと機密ウィンドウのタイトルは英語・日本語・簡体字中国語のものしかなく、国民 ID のマスキングが対象にするのも 2 種類の形式（日本のマイナンバー、中国本土の居民身分証番号）だけです。ほかの言語の Windows では、その言語で表示されたボタンのほとんどがどのリスクキーワードにも一致しないため、厳格承認モードでもクリックの前に確認は出ません。
- **画面に見えているものは、すべて画像として AI クライアントに送られます**。パスワードマネージャーのウィンドウは黒塗りにされますが、画像から個人データを探す処理はありません。
- **Chrome 拡張機能は、あなたとして動作します**。インストールすると、リモートのものを含め、接続されたすべての AI クライアントが、DeskUse のタブの中で、あなたの Chrome プロファイルがサインインしているサイトを使えるようになります。初期設定では、デスクトップと同じく、そこで「支払う」や「送信」をクリックしても確認なしで実行されます。[拒否されるもの][docs-chrome-ext]。
- **プロンプトインジェクション**：画面、ウェブページ、ファイルの中のテキストが、モデルに指示を出そうとすることがあります。サーバーは、画面とウェブのテキストをクライアント向けに「信頼できない内容」としてマークしますが、ファイルの内容やシェルの出力はマークしません。これは緩和策であって、保証ではありません。

**止める**：**Ctrl+Alt+F12** を押すか、コンソールまたはトレイの「緊急停止」を使います。そこから再開するまで、すべてが止まります（stdio の場合は、クライアント側でサーバーを再起動します）。ほかのプログラムがこのショートカットキーを使っている場合は、ボタンだけが機能します。**操作を引き取る**：AI が入力を送っている間にマウスやキーボードを使うと、あなたが再開するまで AI は一時停止します。

使う前に読んでおいてください：[セキュリティモデル][docs-security] · [既知の制限][docs-limits] · [SECURITY.md](SECURITY.md) · [脅威モデル][docs-threat] · [AI の操作を止める][docs-control] · [パソコンから送信されるもの][docs-privacy] · [厳格承認モード][docs-strict]

## しくみ

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="図。AI クライアントが stdio、または OAuth 付きの HTTPS で DeskUse に接続します。サーバーの内部では、ツール呼び出しが安全チェックとポリシーを通過してから、デスクトップ（観測と実行）か、シェル・ファイル・文書・ブラウザーへ進みます。結果はクライアントに戻ります。コンソール、トレイ、停止のショートカットキーは常に人の手元にあります。">
  </picture>
</p>

1. **AI クライアントが `deskuse` を呼び出します**。stdio か、OAuth トークン付きの HTTPS を使います。
2. **サーバーが先に確認します**：緊急停止、直前のあなたの入力、対象ウィンドウ、要素、ポリシー。
3. **見るときは**、画面をキャプチャし、機密ウィンドウを黒塗りにし、UI Automation のツリーを読み取り、必要なら OCR のテキストを加えて、各要素に番号を付けます。
4. **操作するときは**、UI Automation による操作、コントロールへのメッセージ、実際のマウスとキーボードの入力の順に試します。
5. **結果を返します**。新しいスクリーンショットも添えます。詳細：[DeskUse のしくみ][docs-how]

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark.png">
    <img src="assets/readme/console-light.png" width="830" alt="コンソールのスクリーンショット。「現在の制御状態」は「待機中」で、「AI を一時停止」と「緊急停止」のボタン、ショートカットキー Ctrl+Alt+F12 が表示されています。3 つの状態カードは「接続できる範囲：インターネット」「AI クライアント：アクティブ」「承認プロンプト：オフ」で、最後のカードには高リスクのアクションも確認なしで実行されるという注記があります。その下には、仮の MCP アドレス、ペアリングコード、「リモートのアプリ」「Gemini アプリ」「この PC のエージェント」のタブがある「AI クライアントを接続」、用意した例の画像を表示している「最新の観測」、ツール呼び出しとその結果を並べた「アクティビティ」があります。">
  </picture>
  <br><sub><code>http://127.0.0.1:18765/ui</code> のコンソール。サーバーを stdio ではなく単独で起動したときに表示されます。実際のページで、データは撮影用に用意したものです。アドレス、ペアリングコード、観測の画像、ログの各項目と所要時間はすべて仮の値で、計測値ではありません。</sub>
</p>

## ほかの方法との比較

最終確認日：2026-12-03。このプロジェクトの列はソースコードに、もう一方の列はそのプロジェクト自身の README に基づいています。「見つからず」は README にその機能が見当たらなかったという意味で、機能がないという意味ではありません。すべての行、ほかのプロジェクト、出典は[比較ページ][docs-compare]にあります。

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 必要なランタイム | なし：ネイティブの `.exe`。内蔵トンネルは同梱の 2 つ目の `.exe` を使用 | Python 3.14 以降と `uv` |
| 公開 HTTPS アドレスの内蔵 | あり。同梱の Tailscale Funnel サイドカーを使用。Tailscale アカウントが必要 | 見つからず |
| 高リスク操作の前の確認 | **既定では無効**。`--strict-approvals` で、高リスク操作の一覧に対するプロンプトを有効化（HTTP モードのみ） | AI が操作を始めるたびに同意のカウントダウン。応答がなければ操作が始まる |
| テレメトリ | 独自のものはソースコードに見つからず（2026-12-03）。同梱の Tailscale ヘルパーは、動作しているときは常に Tailscale のクライアントログをアップロード | 匿名の利用データ。既定で有効、オプトアウト方式 |
| これまでの実績 | 新しいプロジェクトで、リリース履歴なし | 2025-06 以降 21 リリース。Claude のコネクターディレクトリに掲載 |

ほかのプロジェクトのほうが優れている点：Windows-MCP は Windows 向けとして実績のあるサーバーで、利用者もはるかに多いため、実績を重視し、Python を使える環境なら、まずそちらから始めてください。[Desktop Commander][c-dc] は既存の Excel と Word のファイルを編集できます。[clawdcursor][c-clawdcursor] と [agent-desktop][c-agent-desktop] は macOS と Linux でも動きます。これら 4 つのプロジェクトはどれもパッケージマネージャー、レジストリ、ディレクトリのいずれかからインストールできますが、DeskUse は未署名のバイナリを手動でダウンロードする方式です。[Claude Desktop と ChatGPT デスクトップアプリに内蔵の Computer Use][docs-builtin] は、ベンダー自身が提供するもので、セットアップも不要です。

## よくある質問

**Gemini で Windows パソコンを操作できますか？**
はい、リモートモードはまさにそのために設計されています。Google 公式の Gemini Computer Use は Mac 専用ですが、DeskUse で OAuth 2.1 + 6 桁ペアリングコード保護付きの `*.ts.net/mcp` アドレスを用意し、Gemini ウェブ版の **Settings → Connectors → + Custom** に登録すると Web・モバイル双方から利用できます。公式ヘルプは米国・18 歳以上・個人アカウント・History オン・英語と記載していますが、2026 年 12 月時点では米国外の一部の個人アカウントでもメニューが表示されるようになっています。OAuth 更新時の切断を防ぐ 60 秒冪等猶予も備えています。

**テレメトリは送信されますか？パソコンから何が送られますか？**
DeskUse には、独自のテレメトリ、クラッシュレポート、更新確認の機能はありません（2026-12-03 のソースコード監査による）。同梱の Tailscale ヘルパーは、`--stdio` も `--tunnel none` も付けずにサーバーを起動すると動き出すことがあり、動くと Tailscale に接続して、Tailscale 自身のクライアントログをアップロードします。AI が観測したものはすべて、接続した AI クライアントに送られます。[パソコンから送信されるもの][docs-privacy]をご覧ください。

**これは Google の製品ですか？**
いいえ。DeskUse は独立したオープンソースプロジェクトで、Google とは提携・関係がありません。

詳細：[よくある質問][docs-faq] · [トラブルシューティング][docs-troubleshooting]

## ソースからビルド

Windows 11、Rust 1.89 以降（stable、MSVC ターゲット）、Microsoft C++ Build Tools が必要です。Go は Tailscale ヘルパーをビルドする場合にだけ使います。

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

ビルド結果は `target\release\deskuse.exe` です。[クイックスタート](#クイックスタート)で `C:\Tools\deskuse` と書かれている箇所では、代わりにこの `target\release` フォルダーのフルパスを使ってください。`scripts\build-release.ps1` はリリース版と同じような zip を作成しますが、ライセンスファイルは含まれません。ライセンスファイルを加えるのは、リリースのワークフローだけです。詳しくは[ソースからビルドする][docs-build]と [CONTRIBUTING.md](CONTRIBUTING.md) をご覧ください。

## 既知の制限

すべての一覧は[既知の制限][docs-limits]と [SECURITY.md](SECURITY.md#known-limitations) にあります。特に重要なのは次の点です。

- **まだないもの**：インストーラー、winget・Scoop・MCP Registry への登録（[ファイルは用意済み](packaging/README.md)で、どこにも申請していません）、拡張機能の Chrome ウェブストアへの掲載、対応する Windows の最小バージョンの特定、性能の計測。
- **リモートアクセス**：OAuth のスコープは強制されないため、ペアリングしたクライアントはすべてのアクションを使えます。トークンは暗号化されずに保存されます。ペアリングしたクライアントを一覧表示したり取り消したりする画面はありません。
- **分離**：完全なのは `host` モードだけで、シェルとファイルの操作は常にホスト上で実行されます。確かな境界が必要なら、[VM で実行する][docs-vm]か、別の Windows アカウントを使ってください。

変更履歴：[CHANGELOG.md](CHANGELOG.md)

## 貢献、セキュリティ、サポート

- **貢献する**：[CONTRIBUTING.md](CONTRIBUTING.md) と[行動規範](CODE_OF_CONDUCT.md)をご覧ください。特に役立つのは、クライアントの互換性の報告と UI の翻訳です。
- **脆弱性の報告**：公開の Issue ではなく、[SECURITY.md](SECURITY.md) に記載の方法で、非公開で報告してください。
- **ヘルプ**：[SUPPORT.md](SUPPORT.md)、[ドキュメント][docs]、[Discussions][discussions] をご利用ください。

## ライセンスと権利表記

[MIT ライセンス](LICENSE)で公開しています。サードパーティのコンポーネントは [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) に記載しています。同梱のヘルパーには、Tailscale の `tsnet` ライブラリが組み込まれています。番号マークは、Set-of-Mark というプロンプト手法に基づいています。

**DeskUse は独立したオープンソースプロジェクトです。Google とは提携・関係がなく、Google による承認や後援も受けていません**。Gemini は Google LLC の商標です。Windows は Microsoft の商標です。その他すべての製品名は各所有者の商標であり、ここでは互換性を説明するためにのみ使用しています。

[releases]: https://github.com/huuufu/deskuse/releases
[discussions]: https://github.com/huuufu/deskuse/discussions
[docs]: https://huuufu.github.io/deskuse/ja/
[docs-quickstart]: https://huuufu.github.io/deskuse/ja/start/quickstart/
[docs-verify]: https://huuufu.github.io/deskuse/ja/start/install/#verify-the-download
[docs-smartscreen]: https://huuufu.github.io/deskuse/ja/help/smartscreen/
[docs-remote]: https://huuufu.github.io/deskuse/ja/guides/remote-access/
[docs-strict]: https://huuufu.github.io/deskuse/ja/guides/strict-approvals/
[docs-chrome]: https://huuufu.github.io/deskuse/ja/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/ja/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/ja/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/ja/clients/
[docs-stdio-limits]: https://huuufu.github.io/deskuse/ja/clients/#limits-of-stdio-mode
[docs-report]: https://huuufu.github.io/deskuse/ja/clients/#report-your-result
[docs-claude-code]: https://huuufu.github.io/deskuse/ja/clients/claude-code/
[docs-claude-desktop]: https://huuufu.github.io/deskuse/ja/clients/claude-desktop/
[docs-cursor]: https://huuufu.github.io/deskuse/ja/clients/cursor/
[docs-vscode]: https://huuufu.github.io/deskuse/ja/clients/vscode-copilot/
[docs-codex]: https://huuufu.github.io/deskuse/ja/clients/codex/
[docs-gemini-cli]: https://huuufu.github.io/deskuse/ja/clients/gemini-cli/
[docs-antigravity]: https://huuufu.github.io/deskuse/ja/clients/antigravity/
[docs-cline]: https://huuufu.github.io/deskuse/ja/clients/cline/
[docs-devin]: https://huuufu.github.io/deskuse/ja/clients/devin-desktop/
[docs-other]: https://huuufu.github.io/deskuse/ja/clients/other-clients/
[docs-gemini-app]: https://huuufu.github.io/deskuse/ja/clients/gemini-app/
[docs-gemini-who]: https://huuufu.github.io/deskuse/ja/clients/gemini-app/#who-can-use-this-today
[docs-tools]: https://huuufu.github.io/deskuse/ja/reference/tools/
[docs-defaults]: https://huuufu.github.io/deskuse/ja/concepts/security-model/#what-runs-without-asking
[docs-security]: https://huuufu.github.io/deskuse/ja/concepts/security-model/
[docs-threat]: https://huuufu.github.io/deskuse/ja/concepts/threat-model/
[docs-control]: https://huuufu.github.io/deskuse/ja/concepts/human-control/
[docs-privacy]: https://huuufu.github.io/deskuse/ja/concepts/privacy/
[docs-how]: https://huuufu.github.io/deskuse/ja/concepts/how-it-works/
[docs-compare]: https://huuufu.github.io/deskuse/ja/compare/
[docs-builtin]: https://huuufu.github.io/deskuse/ja/compare/built-in-computer-use/
[docs-faq]: https://huuufu.github.io/deskuse/ja/help/faq/
[docs-troubleshooting]: https://huuufu.github.io/deskuse/ja/help/troubleshooting/
[docs-limits]: https://huuufu.github.io/deskuse/ja/help/known-limitations/
[c-windows-mcp]: https://github.com/CursorTouch/Windows-MCP
[c-clawdcursor]: https://github.com/AmrDab/clawdcursor
[c-dc]: https://github.com/wonderwhy-er/DesktopCommanderMCP
[c-agent-desktop]: https://github.com/vercel-labs/agent-desktop
