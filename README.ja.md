<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
  </picture>
</h1>

<p align="center">
  <b>Gemini・Claude・ChatGPT やあらゆる MCP クライアントから Windows パソコンを操作。AI が何をしているかは画面で確認できます。</b><br>
  Google 公式の Gemini Computer Use は現在 Mac 専用です。DeskUse は、Windows の Computer Use（AI による PC 操作）を Gemini アプリ（Web・スマホ）、claude.ai、ChatGPT、Claude Code、Cursor、Codex に提供します。単一のネイティブ Rust 製 <code>.exe</code> で、Python も Node.js も不要です。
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
  <img src="assets/readme/demo-ja.webp" width="830" alt="アニメーション：琥珀色の光をまとったポインターが検索欄へ飛んで入力し、見つかった 2 件の請求書を書き出します。人がマウスを動かすと手を離し、「再開」のあと続きを行い、請求書の 1 件を指し示します。">
  <br><sub><b>AI の作業中に見える画面。</b>入力欄を見つけて入力し、結果を書き出します。マウスに触れるとすぐに手を離し、「再開」を押すか、最後の操作から 10 秒たつと続きを行います。DeskUse のオーバーレイのコードで描いたもので、アプリは見本です。</sub>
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

DeskUse はオープンソースの **Windows Computer Use MCP サーバー**です。クラウド型の AI アプリ（**Gemini アプリ**、**claude.ai**、**ChatGPT**）は HTTPS で、ローカルの開発エージェント（**Claude Code**、**Cursor**、**Codex**、**VS Code**）は stdio で接続します。

- **スクリーンショットから探すのではなく、コントロールを名前で指定します。** AI は `find: "Save"` を付けて `click` するだけです。同じくらい一致するコントロールが複数ある場合は、推測せずに一覧が返ります。
- **画面が落ち着いてから画像が返ります。** 操作の後、画面の変化が止まってからスクリーンショットを返し、何を操作したか、何が変わったかも示します。
- **AI が何をしているかが見えます。** AI 専用のポインターが、柔らかい光と「マウスポインターを操作中」の文字を伴って表示されます。操作対象は枠で示され、ステータス表示がいま起きていることを伝えます。
- **マウスに触れれば操作を引き取れます。** AI が前面のウィンドウでクリックや入力をしている最中にあなたが入力すると AI は一時停止し、ステータス表示に「再開」と「停止」のボタンが出ます。
- **Windows の空白を埋めます（2026-12）：** Claude / ChatGPT デスクトップ内蔵の Computer Use は前面のカーソルを専有し、Claude Code CLI には GUI の Computer Use がなく、Windows-MCP は Python 3.14+ と `uv` が必要です。
- **単一のネイティブ Rust 製 `.exe`：** Python も Node.js も不要です。同梱の `deskuse-tsfunnel.exe` が、OAuth 2.1 と 6 桁のペアリングコードを備えた `*.ts.net` の HTTPS アドレスを追加します。
- **多言語 UI：** 英語・簡体字中国語・日本語に対応し、Chrome 拡張機能は 8 言語に対応します。モデルが読む内容は英語だけです。

## クイックスタート

> [!IMPORTANT]
> 承認プロンプトは**既定で無効**です。AI はあなたに確認せず、あなたの Windows アカウントの権限で、実際のパソコンを操作します。先に[安全性](#安全性)を読み、試しても困らないパソコンか VM で使ってください。

以下は、Claude Code、Cursor、Codex など、同じパソコン上の AI クライアントで使う手順です。トンネルもアカウントも要りません。Windows 11 で開発しており、Windows 10 は未検証です。

**1. ダウンロードして展開する**。[Releases ページ][releases]から Windows 用の zip を入手し、[チェックサムを検証][docs-verify]してから、`C:\Tools\deskuse` などのフォルダーに展開します。[ソースからビルド](#ソースからビルド)することもできます。

<a href="https://huuufu.github.io/deskuse/ja/help/smartscreen/"><img alt="Binaries: not code-signed yet" src="https://img.shields.io/badge/binaries-not%20code--signed%20yet-yellow"></a> そのため、初回の実行時に Windows SmartScreen が警告を表示します。[表示される内容][docs-smartscreen]をご覧ください。

**2. クライアントに追加する**。PowerShell で `connect` を実行すると、このパソコンで見つかった AI クライアントが一覧表示されます。名前を付けて実行すると、そのクライアントに DeskUse が追加されます。追加したら、クライアントを起動し直してください。

```powershell
cd C:\Tools\deskuse
.\deskuse.exe connect
.\deskuse.exe connect claude-code
```

クライアント自身の設定に項目を 1 つ追加するだけで、ほかの部分は変えません（[詳しいしくみ][docs-connect]）。`connect` が対応していないクライアントでは、[手動で項目を追加](#ai-クライアントを接続する)してください。

**3. 安全な最初のタスクを試す**。`List my open windows and describe the screen. Do not click anything.` と頼み、次に `Open Notepad and type "Hello from my AI client".` のような小さな操作を試します。

うまく動かないときは、`.\deskuse.exe doctor` を実行すると、何も変更せずにパソコンの状態を報告します。詳しくは[トラブルシューティング][docs-troubleshooting]をご覧ください。

**Ctrl+Alt+F12** ですべてが止まります。ステータス表示の「再開」を押すと、AI は作業を続けられます。この方法（stdio）で起動したサーバーは、ネットワークポートを開かず、コンソールもトレイアイコンもありません。[stdio モードの制限][docs-stdio-limits] · [詳しい手順][docs-quickstart]

**クラウド上のアプリから使う場合**（Gemini アプリ、claude.ai、ChatGPT デスクトップ）は、サーバーを単独で起動します。同梱のヘルパーがパソコンに `*.ts.net` の公開アドレスを割り当て（Tailscale アカウントが必要）、新しいクライアントは、パソコンにだけ表示される 6 桁のペアリングコードで 1 つずつ承認します。先に[リモートアクセス][docs-remote]をお読みください。Gemini アプリについては、[現在これを使える人][docs-gemini-who]も確認してください。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/consent-dark.png">
    <img src="assets/readme/consent-light.png" width="830" alt="認可ページのスクリーンショット。見出しは「このクライアントに、この PC の操作を許可しますか？」。左側には、接続を求めているクライアント、許可する内容、そしてこの PC が厳格承認モードで動いていないかぎり承認プロンプトはオフであるという警告があります。右側にはペアリングコードの入力欄と、「接続を許可」と「拒否」のボタンがあります。">
  </picture>
  <br><sub>リモートのクライアントがブラウザーで開く認可ページ。実際のページで、データは撮影用に用意したものです。クライアント名とそのアドレスは仮の値です。</sub>
</p>

## AI クライアントを接続する

サーバー本体（stdio、OAuth とペアリングを使う HTTP、`observe`、`type`、`click`、`--strict-approvals`、緊急停止）は、**2026-12-07 に Windows 11 Build 26200 でエンドツーエンドの実機検証**を行いました。クライアント別の設定項目は、`connect` が書き込むものも手動で追加するものも、**ベンダー文書に基づくもの**（2026-12-07 確認）で、実行結果の報告を待っています。[結果を報告してください][docs-report]。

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

表の Claude Code から Cline までのクライアントは、`deskuse.exe connect` でローカル接続を設定できます。DeskUse を単独で起動しているときは、コンソールの「接続」画面のボタンでも同じことができます。プログラムを別の場所に移したら、もう一度接続してください。

そのほかのローカルクライアントの場合や、手動で設定する場合：ほとんどのクライアントでは、MCP の設定ファイルに次のブロックを追加します。[例外と Windows でのパスの書き方][docs-clients]も確認してください。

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
| **見る** | 番号付きの要素を描き込んだスクリーンショット（`observe`）、表示されている文字によるコントロールの検索（`find`）、ウィンドウのテキスト（`read`）、小さな範囲の拡大（`zoom`）、ウィンドウの一覧 | スクリーンショットで番号が付くのは、前面のウィンドウまたは対象ウィンドウの最大 120 要素です。`find` はその上限を超えて探します。アプリがコントロールをあまり公開しない場合は、Windows の OCR が補います。OCR はオフラインで動き、対応するのはインストール済みの言語です。デスクトップのロックが解除されている必要があります。 |
| **操作する** | 表示されている文字、番号、座標で指定したコントロールへのクリック、入力、スクロール、ドラッグ、ポインターを重ねる操作。1 回の呼び出しでのメニュー項目の選択（`menu: "File > Export as PDF"`）。`type` でのドロップダウンリストの項目の選択、日付の入力、スライダーの設定。ショートカットキー、ウィンドウ、クリップボード（テキストとファイル）、アプリの起動 | `role`、`near`（「Invoice 42」の近くの「Delete」）、`nth` で、似たコントロールを区別します。まず UI Automation を試すため、多くの操作ではポインターが動きません。メニュー項目はバックグラウンドでも選択でき、従来型のプログラムでも同じです。 |
| **バックグラウンドで操作する** | あなたのウィンドウの後ろにあるウィンドウを使う操作（`background: true`）。あなたは別のウィンドウで作業を続けられ、マウス、キーボード、フォーカスは取られません | プロンプトでウィンドウの名前と「バックグラウンドで」を伝えるか、設定で既定にします。この間はあなたが入力しても AI は一時停止せず、止めるにはショートカットキーを使います。ドラッグと右クリックはウィンドウを前面に出す必要があり、ほかのウィンドウに完全に隠れたブラウザーは描画を止めます。[ガイド][docs-background]をご覧ください。 |
| **待つ・繰り返す** | コントロール、ウィンドウ、ダウンロードの完了、画面が落ち着くのを待つ。1 回の `batch` で最大 50 手順を実行し、その手順をレシピとして保存する | 時間内に起きなければ `TIMEOUT` になります。レシピには、要素番号、スクリーンショットの座標、Chrome のページ内の手順、秘密情報らしいテキストは保存できません。コンソールの「レシピ」画面では、AI を使わずに、自分でレシピを確認、実行、削除できます。 |
| **示す・頼む** | 画面の場所を指し示す（`point`）、ステータス表示に 1 行を出す（`notify`）、パスワードや CAPTCHA のために操作を引き渡す（`request_human`） | `point` は何もクリックしません。`request_human` の後は、あなたが制御を返すまで AI は先に進みません。 |
| **シェル** | PowerShell、`pwsh`、`cmd` のセッション | あなたの Windows アカウントの権限で実行されます。 |
| **ファイル** | 一覧表示、読み取り、書き込み、編集、検索 | ファイルツールは、`C:\Windows`、`C:\Program Files` とほかの 4 つのシステムフォルダーの下への書き込みを拒否します。このルールはシェルコマンドには適用されません。 |
| **文書** | Excel、Word、PDF（テキスト）、CSV の読み取り。`.xlsx` と `.docx` の書き込み | Office は不要です。同じ名前のファイルがあると、確認せずに置き換えます。既存のファイルをその場で編集することはできず、スキャンした PDF も読み取れません。 |
| **ブラウザー** | Chrome でのタブの一覧表示、アドレスを開く操作、ページのテキストの読み取り | 対象は、デバッグ用のポートを付けて自分で起動した Chrome だけです。Chrome 136 以降はこのポートを別のプロファイルでしか開かないため、普段の Chrome は使えません（普段の Chrome は次の行をご覧ください）。未検証です。[ガイド][docs-chrome]をご覧ください。 |
| **あなたの Chrome** | 普段使っているサインイン済みの Chrome を、バックグラウンドで開く・読む・クリックする・入力する・フォームに記入する・スクリーンショットを撮る | DeskUse 拡張機能（2.1.0 以降）が必要です。初期状態ではオフで、`deskuse.exe chrome-install` を実行し、Chrome に拡張機能を読み込みます（「デベロッパー モード」、「パッケージ化されていない拡張機能を読み込む」）。動作するのは「DeskUse」タブグループのタブだけで、銀行・決済・暗号資産取引所のサイトとパスワード欄は拒否され、JavaScript の実行は自分でオンにしない限りオフのままです。Chrome 158 を使った 1 台のパソコンで検証しました。[ガイド][docs-chrome-ext]をご覧ください。 |

既定では、クライアントに見えるツールは統合ツール `deskuse` の 1 つだけです。そのため、一度許可すると、シェルコマンドを含むすべてのアクションを許可したことになります。`--full-tools` を付けると、サーバーは 41 個のツール（`deskuse` と 40 個の個別ツール）を一覧に出します（[リファレンス][docs-tools]）。複数の手順をまとめる `batch` は、既定では最後の手順の結果を示すスクリーンショットを返します。ファイルとコマンドだけの場合、スクリーンショットは返しません。

## 安全性

以下が既定の動作です（[表の全体][docs-defaults]）。

| AI が行うこと | 既定 | `--strict-approvals` を付けた場合 |
|---|---|---|
| 画面を見る、ファイルを読む、通常のウィンドウでクリックや入力をする | 実行 | 実行 |
| ファイルツールでファイルを作成・上書き・編集する。高リスクのパターンに一致しないシェルコマンドを実行する（スクリプトの実行、`Copy-Item`、`Invoke-WebRequest`、`git push`） | 実行 | **実行：確認は出ません** |
| 「支払う」「削除」「送信」をクリックする、ターミナルに入力する、ウィンドウを閉じる、`Remove-Item` や `taskkill` を実行する、許可リストにないアプリを起動する | **確認なしで実行** | 先に確認します。60 秒以内に応答がなければ拒否します。 |
| パスワードマネージャーのウィンドウや Windows のサインイン画面を操作する。パスワード欄をクリックする。呼び出しが対象に指定したパスワード欄や、キーボードフォーカスのあるパスワード欄に入力する。破壊的なパターンに一致するテキストを実行する（ドライブのフォーマット、`diskpart`、シャドウコピーの削除）。ファイルツールで `C:\Windows` 以下に書き込む。サーバー自身のシークレットを読む | 拒否 | 拒否 |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-approval-dark-ja.webp">
    <img src="assets/readme/console-approval-light-ja.webp" width="830" alt="コンソールのスクリーンショット。AI が、あるフォルダーで PowerShell のコマンドを実行する承認を求めています。カードには、コマンド、プログラム、モデルが示した理由、DeskUse が確認する理由、拒否されるまでのカウントダウン、そして「今回だけ許可」「拒否」「同種の操作を 10 分間許可」のボタンが表示されています。">
  </picture>
  <br><sub>コンソールで承認を待つ高リスクのコマンド。これが表示されるのは <code>--strict-approvals</code> を付けた場合だけです。実際のページで、データは撮影用に用意したものです。コマンド、フォルダー、理由は仮の値です。</sub>
</p>

**インストールする前に知っておくべき制限**

- **承認プロンプトは既定で無効です**。`--strict-approvals` を付けると、高リスクの操作の前に Windows のダイアログで確認が表示されます。サーバーを単独で起動しているときは、コンソールにも表示されます。
- **厳格承認モードでも、ファイルの書き込みと通常のシェルコマンドには確認が出ません**。スクリプトを書き出してから実行する場合も、その内容について確認が出ることはありません。例外は、AI クライアントがどのプログラムを起動するかを決めるファイルです。
- **「拒否」はパターンによるフィルターで、サンドボックスではありません**。パスは書かれたとおりに読まれます。`Remove-Item C:\projects\build -Recurse -Force` は拒否されますが、同じコマンドでも `.\build` と書けば拒否されません。システムフォルダーのルールが対象にするのはファイルツールだけで、一部のルールは `cmd /c …` や `powershell -Command …` の中までは調べません。
- **パスワード欄**：フォーカスのあるパスワード欄へのショートカットキーや貼り付けはチェックされません。
- **トンネルの既定は `auto` です**。stdio 経由ではなく単独で起動すると、ダブルクリックで起動した場合でも、OAuth で保護されたこのパソコンのエンドポイントがインターネットに公開されることがあります。`--tunnel none` を付けると、ローカルだけで動きます。
- **リモート操作ソフト**：そうしたソフトが送る入力では AI は一時停止しません。`control_guard.count_remote_input` を有効にすると停止するようになります。
- **対応言語は 3 つだけです**。リスクキーワードと機密ウィンドウのタイトルは英語・日本語・簡体字中国語のものしかなく、国民 ID のマスキングは 2 種類の形式（日本のマイナンバー、中国本土の居民身分証番号）が対象です。ほかの言語の Windows では、ほとんどのボタンがどのリスクキーワードにも一致しないため、厳格承認モードでもクリックの前に確認は出ません。
- **画面に見えているものは、すべて画像として AI クライアントに送られます**。パスワードマネージャーのウィンドウは黒塗りにされますが、画像から個人データを探す処理はありません。
- **Chrome 拡張機能は、あなたとして動作します**。インストールすると、リモートのものを含め、接続されたすべての AI クライアントが、DeskUse のタブの中で、あなたの Chrome プロファイルがサインインしているサイトを使えるようになります。初期設定では、デスクトップと同じく、そこで「支払う」や「送信」をクリックしても確認なしで実行されます。[拒否されるもの][docs-chrome-ext]。
- **プロンプトインジェクション**：画面、ウェブページ、ファイルの中のテキストが、モデルに指示を出そうとすることがあります。サーバーは、画面とウェブのテキストをクライアント向けに「信頼できない内容」としてマークしますが、ファイルの内容やシェルの出力はマークしません。これは緩和策であって、保証ではありません。

**画面に表示されるもの**：AI がデスクトップで作業している間、DeskUse は AI のポインター、操作対象を囲む枠、画面の縁の光、ステータス表示を描きます。バックグラウンドで作業している間は、ステータス表示だけです。クリックを受け付けるのはステータス表示のボタンだけです。AI が撮るスクリーンショットには、このオーバーレイは写りません。シェル、ファイル、文書、ブラウザーの操作は表示されません。

**操作を引き取る**：AI がクリック、入力、スクロール、ドラッグをしている間にマウスやキーボードを使うと、AI は一時停止します。あなたの入力がない状態が 10 秒続くと（ステータス表示でカウントダウンします）、制御は AI に戻ります（`config.json` の `control_guard.resume_after_idle_sec`。0 で無効）。その後 30 秒以内にもう一度割り込むと、あなたが「再開」を押すまで AI は待ちます。バックグラウンドでの操作は一時停止しないので、次の方法で止めてください。

**止める**：**Ctrl+Alt+F12** を押すか、コンソールの「停止」またはトレイの「緊急停止」を使います。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まり、コンソール、トレイ、ステータス表示のいずれかで「再開」を押すまで止まったままです。ステータス表示は、AI が作業を続けようとすると再び現れます。ほかのプログラムがこのショートカットキーを使っている間は、AI の作業中とその後 1 分間だけ機能します。

**見るだけにする**：トレイメニューまたはコンソールで「見るだけで操作しない」をオンにすると（`config.json` では `control_guard.look_only`）、AI は画面を見たり、ファイル、文書、ウェブページを読んだりできますが、何も変更しません。入力、ウィンドウの変更、プログラムの起動、コマンドの実行、ファイルの書き込み、ブラウザーの操作はすべて拒否されます。

使う前に読んでおいてください：[セキュリティモデル][docs-security] · [既知の制限][docs-limits] · [SECURITY.md](SECURITY.md) · [脅威モデル][docs-threat] · [AI の操作の確認と停止][docs-control] · [パソコンから送信されるもの][docs-privacy] · [厳格承認モード][docs-strict]

## しくみ

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/how-it-works-dark.png">
    <img src="assets/readme/how-it-works-light.png" width="830" alt="図。AI クライアントが stdio、または OAuth 付きの HTTPS で DeskUse に接続します。ツール呼び出しは安全チェックとポリシーを通過してから、デスクトップか、シェル・ファイル・文書・ブラウザーへ進みます。結果はクライアントに戻ります。コンソール、トレイ、停止のショートカットキーは常に人の手元にあります。">
  </picture>
</p>

1. **AI クライアントが `deskuse` を呼び出します**。stdio か、OAuth トークン付きの HTTPS を使います。
2. **サーバーが先に確認します**：緊急停止、直前のあなたの入力、対象ウィンドウ、要素、ポリシー。
3. **コントロールを探すときは**、まずその文字を UI Automation に問い合わせ、次に Windows の OCR で画面の画素から探します。**見るときは**、画面をキャプチャし、機密ウィンドウを黒塗りにし、コントロールを読み取り、必要なら OCR のテキストを加えて、各要素に番号を付けます。
4. **クリックするときは**、UI Automation による操作、コントロールへのメッセージ、実際のマウスの順に試します。**入力するときは**、欄をクリックし、キーボードと同じように 1 文字ずつ送ります。バックグラウンドでは、マウスもキーボードも使いません。
5. **画面が落ち着いてから結果を返します**。操作の結果、何を操作したか、何が変わったか、そして新しいスクリーンショットです。詳細：[DeskUse のしくみ][docs-how]

計測に使ったパソコンでは、小さなウィンドウの観測は 50～55 ms（2.1.1 では 460～485 ms）、Chrome のページの観測は約 100 ms（2.1.1 では 285～320 ms）でした。操作後の画像は、画面が落ち着いた状態で 28～45 ms（2.1.1 では 93～102 ms）でした。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/console-dark-ja.webp">
    <img src="assets/readme/console-light-ja.webp" width="830" alt="AI の作業中のコンソールのスクリーンショット。デスクトップの画像に、AI のポインターと琥珀色の光、クリックしているメニュー項目を囲む枠が見えます。隣には最近の操作のタイムラインと、それぞれにかかった時間があります。上部のバーは今していることを示し、「一時停止」と「停止」のボタンがあります。">
  </picture>
  <br><sub><code>http://127.0.0.1:18765/ui</code> のコンソール。サーバーを stdio ではなく単独で起動したときに表示されます。実際のページで、データは撮影用に用意したものです。アプリ、ログの項目、所要時間は仮の値で、計測値ではありません。</sub>
</p>

## ほかの方法との比較

最終確認日：2026-12-03。このプロジェクトの列はソースコードに、もう一方の列はそのプロジェクト自身の README に基づいています。「見つからず」は README にその機能が見当たらなかったという意味で、機能がないという意味ではありません。すべての行、ほかのプロジェクト、出典は[比較ページ][docs-compare]にあります。

| | DeskUse | [Windows-MCP][c-windows-mcp] |
|---|---|---|
| 必要なランタイム | なし：ネイティブの `.exe`。内蔵トンネルは同梱の 2 つ目の `.exe` を使用 | Python 3.14 以降と `uv` |
| 公開 HTTPS アドレスの内蔵 | あり。同梱の Tailscale Funnel サイドカーを使用。Tailscale アカウントが必要 | 見つからず |
| 高リスク操作の前の確認 | **既定では無効**。`--strict-approvals` で、高リスク操作の一覧に対するプロンプトを有効化 | AI が操作を始めるたびに同意のカウントダウン。応答がなければ操作が始まる |
| テレメトリ | 独自のものはソースコードに見つからず（2026-12-03）。同梱の Tailscale ヘルパーは Tailscale のクライアントログをアップロード | 匿名の利用データ。既定で有効、オプトアウト方式 |
| これまでの実績 | 新しいプロジェクトで、最初のリリースは 2026-12-07 | 2025-06 以降 21 リリース。Claude のコネクターディレクトリに掲載 |

ほかのプロジェクトのほうが優れている点：Windows-MCP は Windows 向けとして実績のあるサーバーで、利用者もはるかに多いため、実績を重視し、Python を使える環境なら、まずそちらから始めてください。[Desktop Commander][c-dc] は既存の Excel と Word のファイルを編集できます。[clawdcursor][c-clawdcursor] と [agent-desktop][c-agent-desktop] は macOS と Linux でも動きます。この 4 つはいずれも、パッケージマネージャー、レジストリ、ディレクトリのいずれかからインストールできます。[Claude Desktop と ChatGPT デスクトップアプリに内蔵の Computer Use][docs-builtin] は、ベンダー自身が提供するもので、セットアップも不要です。

## よくある質問

**Gemini で Windows パソコンを操作できますか？**
はい、リモートモードで操作できます。パソコンに、OAuth 2.1 とペアリングコードで保護された `*.ts.net/mcp` アドレスが割り当てられるので、Gemini ウェブ版の **Settings → Connectors → + Custom** に追加します（追加後は Web でもモバイルでも使えます）。Google のヘルプには米国・18 歳以上・個人アカウント・History オン・英語と記載されていますが、2026 年 12 月時点では米国外の一部の個人アカウントにもカスタムコネクターの画面が表示されるため、ご自身の Gemini の設定メニューを確認してください。Gemini アプリ自体を通した一連の流れは、まだエンドツーエンドでテストしていません。

**AI の操作を見ながら、その間もパソコンを使えますか？**
はい。AI のポインターとステータス表示が、デスクトップでの操作を示します。[バックグラウンドで][docs-background]作業するように頼むと、AI はあなたのウィンドウの後ろにあるウィンドウを使い、マウスとキーボードはあなたが使えます。それ以外の場合は、マウスとキーボードを AI と共有します。AI の操作中にあなたが入力すると AI は一時停止し、操作と操作の間であれば、次の操作はあなたの入力が 1.5 秒止まるまで待ち、約 4 秒たっても止まらなければ失敗します。[AI の操作の確認と停止][docs-control]。

**AI はクリックのたびにスクリーンショットが必要ですか？**
いいえ。コントロールを名前で指定でき、操作後に新しいスクリーンショットが返ります。名前のないアイコンには、先にスクリーンショットが必要です。

**テレメトリは送信されますか？パソコンから何が送られますか？**
DeskUse には、独自のテレメトリ、クラッシュレポート、更新確認の機能はありません（2026-12-03 のソースコード監査による）。同梱の Tailscale ヘルパー（`--stdio` も `--tunnel none` も付けずに起動すると動き出すことがあります）は、Tailscale 自身のクライアントログをアップロードします。AI が観測したものはすべて、接続した AI クライアントに送られます。[パソコンから送信されるもの][docs-privacy]をご覧ください。

詳細：[よくある質問][docs-faq] · [トラブルシューティング][docs-troubleshooting]

## ソースからビルド

Windows 11、Rust 1.89 以降（stable、MSVC ターゲット）、Microsoft C++ Build Tools が必要です。Go は Tailscale ヘルパーをビルドする場合にだけ使います。

```powershell
git clone https://github.com/huuufu/deskuse.git
cd deskuse
cargo build --release --locked -p winuse-cli
```

ビルド結果は `target\release\deskuse.exe` です。このファイルのあるフォルダーで、[クイックスタート](#クイックスタート)の手順 2 に進んでください。`scripts\build-release.ps1` はリリース版と同じような zip を作成しますが、ライセンスファイルは含まれません。ライセンスファイルを加えるのは、リリースのワークフローだけです。詳しくは[ソースからビルドする][docs-build]と [CONTRIBUTING.md](CONTRIBUTING.md) をご覧ください。

## 既知の制限

すべての一覧は[既知の制限][docs-limits]と [SECURITY.md](SECURITY.md#known-limitations) にあります。特に重要なのは次の点です。

- **まだないもの**：インストーラー、winget・Scoop・MCP Registry への登録（[ファイルは用意済み](packaging/README.md)で、どこにも申請していません）、拡張機能の Chrome ウェブストアへの掲載、対応する Windows の最小バージョンの特定、複数のパソコンでの性能計測値。
- **リモートアクセス**：OAuth のスコープは強制されないため、ペアリングしたクライアントはすべてのアクションを使えます。トークンは暗号化されずに保存されます。ペアリングしたクライアントを一覧表示したり取り消したりする画面はありません。
- **分離**：完全なのは `host` モードだけで、シェルとファイルの操作は常にホスト上で実行されます。確かな境界が必要なら、[VM で実行する][docs-vm]か、別の Windows アカウントを使ってください。

変更履歴：[CHANGELOG.md](CHANGELOG.md)

## 貢献、セキュリティ、サポート

- **貢献する**：[CONTRIBUTING.md](CONTRIBUTING.md) と[行動規範](CODE_OF_CONDUCT.md)をご覧ください。特に役立つのは、クライアントの互換性の報告と UI の翻訳です。
- **脆弱性の報告**：公開の Issue ではなく、[SECURITY.md](SECURITY.md) に記載の方法で、非公開で報告してください。
- **ヘルプ**：[SUPPORT.md](SUPPORT.md)、[ドキュメント][docs]、[Discussions][discussions] をご利用ください。

## コミュニティ

<a href="https://linux.do"><img src="https://linux.do/logo-128.svg" alt="LINUX DO" height="24" align="absmiddle"></a> このプロジェクトは [LINUX DO](https://linux.do) コミュニティを認め、支持しています。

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
[docs-background]: https://huuufu.github.io/deskuse/ja/guides/work-in-background/
[docs-chrome]: https://huuufu.github.io/deskuse/ja/guides/chrome-cdp/
[docs-chrome-ext]: https://huuufu.github.io/deskuse/ja/guides/chrome-extension/
[docs-vm]: https://huuufu.github.io/deskuse/ja/guides/run-in-a-vm/
[docs-build]: https://huuufu.github.io/deskuse/ja/guides/build-from-source/
[docs-clients]: https://huuufu.github.io/deskuse/ja/clients/
[docs-connect]: https://huuufu.github.io/deskuse/ja/clients/#with-one-command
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
