---
title: "トラブルシューティング：接続できない・動かないとき"
description: "DeskUse の MCP サーバーに接続できない・動かないときの対処法。切断、spawn ENOENT、画面キャプチャの失敗、入力のブロック、AI の一時停止、トンネルのサインイン待ちなど。"
sidebar:
  order: 10
---

DeskUse のトラブルの多くは、クライアントの設定でのパスの誤り、画面のロック、AI の一時停止や停止、まだ準備ができていないトンネルのいずれかが原因です。まず `deskuse.exe doctor` を実行してから、以下で該当するメッセージや症状を探してください。

各項目は同じ形式で、まず対処法、次に原因、最後に詳しい情報の参照先を示しています。エラーコードの詳しい説明は[エラーコードのリファレンス](../reference/error-codes.md)にあります。

## まず `doctor` を実行する

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

`doctor` は JSON のレポートを 1 つ出力するだけで、何も変更しません。多くの疑問に答えてくれるのは次のフィールドです。

| フィールド | わかること |
| --- | --- |
| `version` | バグ報告に書くバージョン。 |
| `config_path`、`policy_path` | プログラムが読み込む `config.json` と `policy.yaml`。 |
| `autonomous_mode` | `true` は、`config.json` で承認プロンプトが無効になっていること（既定）を示します。実行中のサーバーに付けた `--strict-approvals` フラグは、ここには反映されません。 |
| `elevated_admin` | `true` は管理者として実行されていることを示します。その場合、AI が起動するものもすべて管理者として実行されます。 |
| `monitors`、`monitors_count` | 認識している画面と、それぞれの拡大率。 |
| `winrt_ocr_available` | あなたのユーザーで Windows OCR を使えるかどうか。 |
| `tsnet_sidecar_exe`、`system_tailscale_running`、`cloudflared_exe` | 既定のモード `auto` がどのトンネルを選ぶか。 |
| `chrome_cdp_reachable` | デバッグ用ポートを開いた Chrome が応答するかどうか。 |

すべてのフィールド：[コマンドラインリファレンス](../reference/cli.md#doctor)

## インストールと起動

### 「Windows によって PC が保護されました」（Windows protected your PC）

**対処法：** `SHA256SUMS` でダウンロードしたファイルを検証してから、**詳細情報**、**実行**の順に選ぶか、ファイルのブロックを解除します。**原因：** バイナリがコード署名されていないため、SmartScreen がこのプログラムを認識できません。**詳細：** [「Windows によって PC が保護されました」：SmartScreen のブロックを解除して実行する](./smartscreen.md)

### ウイルス対策ソフトが `deskuse.exe` や `deskuse-tsfunnel.exe` を検出する

**対処法：** `SHA256SUMS` とビルド証明（build attestation）でファイルを検証し、本物であれば、ウイルス対策ソフトのベンダーに誤検出として報告してください。ウイルス対策ソフトを無効にしてはいけません。**原因：** このプログラムは画面をキャプチャし、ほかのプログラムに入力を送り、シェルコマンドを実行し、トンネルを開くことができます。これらは一部のマルウェアも行う動作です。**詳細：** [ウイルス対策ソフトの警告](./smartscreen.md#antivirus-warnings)

### ポート 18765 が使用中のため、起動時にサーバーが終了する

**対処法：** そのポートを使っているプログラムを停止するか、`serve --port <number>`（または `config.json` の `server.port`）で別のポートを指定して DeskUse を起動します。**原因：** HTTP サーバーは、トンネルを起動する前に既定で `127.0.0.1:18765` にバインドします。ポートが使用中だと、`Error:` で始まる行を出力して起動が止まります。stdio モードはポートを開かないため、影響を受けません。**詳細：** [コマンドラインリファレンス](../reference/cli.md#serve)

### `failed parsing config JSON at …` または `failed decoding config JSON at …`

**対処法：** メッセージに表示された `config.json` を開いて JSON を修正し（カンマや引用符の抜け、パス中のバックスラッシュが 1 つだけになっている、など）、もう一度起動します。**原因：** どのコマンドも、最初に `config.json` を読み込みます。JSON として不正な場合は 1 つ目のメッセージで、値の型が違う場合（たとえば `true` を期待している箇所に引用符付きの `"true"` がある場合）は 2 つ目のメッセージで止まります。キーを削除すると、そのキーは既定値に戻ります。**詳細：** [設定の読み込み元](../reference/config.md#where-configuration-comes-from)

### 2 回目に起動すると、コンソールが開くだけで終了する

**対処法：** これは想定どおりの動作です。すでに動いているほうを、そのトレイアイコンから使ってください。**原因：** HTTP モードのサーバーは、設定ファイル 1 つにつき 1 つしか動きません。2 回目の起動では `[DeskUse] Already running. Opening the console of the running copy:`（日本語表示では「[DeskUse] すでに起動しています。起動中のコピーのコンソールを開きます:」）とコンソールのアドレスを出力し、そのアドレスをブラウザーで開いて、ステータス 0 で終了します（`--silent` を付けると、何も出力せず、何も開かずに終了します）。独自の `--config` ファイルを指定して起動したものは、別に動きます。**詳細：** [一度に動かせるのは 1 つだけ](../guides/autostart-and-tray.md#one-instance-at-a-time)

### ローカルコンソールにロック画面が表示される

**対処法：** トレイアイコンからコンソールを開きます（アイコンをダブルクリックするか、メニューで**コンソールを開く**を選びます）。**原因：** コンソールキーはサーバーのメモリ上にしかなく、起動するたびに変わります。トレイからは、ブラウザーのタブをサインインさせる 1 回限りのリンクが開きます。以前の起動時から残っているタブや、手で入力したアドレスにはキーがありません。トレイがない場合は、`DESKUSE_PRINT_CONSOLE_KEY=1` を設定してサーバーを起動し、起動時のバナーに表示されるキーを入力します。**詳細：** [コンソールへのサインイン](../guides/autostart-and-tray.md#signing-in-to-the-console)

## AI クライアントの接続

### クライアントでサーバーが「切断」や「失敗」と表示される

**対処法：** クライアントの設定にあるコマンドを、そのままターミナルで実行して（たとえば `C:\Tools\deskuse\deskuse.exe serve --stdio`）、出力を読み、設定を修正します。**原因：** ローカルのクライアントはサーバーを自分で起動するため、パスの誤り、引数の不足、壊れた JSON ファイルがあると、ツールの呼び出しより前に止まってしまいます。DeskUse が対応しているクライアントなら、`deskuse.exe connect` でそのクライアントが何を起動するかを確認でき、`deskuse.exe connect <name>` で正しいエントリーを書き込み直せます（[`connect`](../reference/cli.md#connect)）。それ以外の場合は、次の点を確認してください。

1. `command` が、フォルダーではなく `deskuse.exe` 自体の絶対パスになっている
2. JSON 内のバックスラッシュが 2 つずつ重ねてある（`C:\\Tools\\deskuse\\deskuse.exe`）
3. 引数に `serve` と `--stdio` が含まれている。これがないと、プログラムはクライアントと通信せずに、HTTP サーバーとトレイを起動してしまう
4. プログラムを `cmd /c` で包んでいない

コマンドが正しく起動すると、ログの行を出力して待機します。<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了してください。**詳細：** [どのクライアントでも同じブロック](../clients/index.md#the-same-block-everywhere)、および[各クライアントのページ](../clients/index.md)にある「うまくいかないとき」の節

### `spawn … ENOENT`

**対処法：** `command` に `deskuse.exe` のフルパスを指定します（例：`C:\Tools\deskuse\deskuse.exe`）。**原因：** `ENOENT` は「no such file or directory」（そのようなファイルやディレクトリはない）という意味で、起動するよう指示されたプログラムをクライアントが見つけられなかったことを示します。DeskUse には Python、`uv`、Node.js は不要なので、`spawn uv ENOENT` や `spawn uvx ENOENT` はこのサーバーではなく、Python ベースの別のサーバーの設定項目から出ています。**詳細：** [Claude Code：`spawn … ENOENT`](../clients/claude-code.md#spawn--enoent)

### クライアントでツールの呼び出しがタイムアウトする

**対処法：** AI が停止または一時停止していないか（[停止・一時停止・拒否](#stopped-paused-or-refused)を参照）、パソコンに承認の確認が表示されたままになっていないか、別のアプリがデスクトップを使っていないかを確認します。そのうえで、長いシェルコマンドのために必要なら、クライアント側のタイムアウトを延ばします。**原因：** `--strict-approvals` を付けていると、高リスクの操作はあなたの回答を最大 60 秒待ちます。マウス、キーボード、ウィンドウを使う操作は、DeskUse を使う別のアプリがデスクトップで作業している間、最大 45 秒待ちます。シェルコマンドは、結果を返すまで最大で `timeout_ms`（既定は 30 秒）待ちます。`wait` には最大 30 秒かかることがあり、あなたがマウスで割り込んだ呼び出しは、制御が戻るまで最大 45 秒待ちます。stdio モードでは、そうした呼び出しが終わるまで、後続のツール呼び出しはすべて待たされます（[stdio モードの制限](../clients/index.md#limits-of-stdio-mode)）。さらに、クライアントごとに独自の制限があります。**詳細：** [Cursor の MCP タイムアウト](../clients/cursor.md#cursor-mcp-timeout-or-failed-tool-call)、[Codex](../clients/codex.md#tool-calls-time-out)、[Claude Code の制限](../clients/claude-code.md#claude-code-limits-that-matter-here)

### クライアントに表示されるツールが `deskuse` の 1 つだけ

**対処法：** 修正の必要はありません。41 個のツール（`deskuse` と 40 個の個別ツール）を使いたい場合は、`--full-tools` を付けてサーバーを起動します。**原因：** 既定では、サーバーは統合ツール `deskuse` を 1 つだけ公開し、その `action` パラメーターで操作を選びます。どのクライアントでも、どのトランスポートでも、同じ一覧が見えます。**詳細：** [ツールは 1 つ、または 41 個](../reference/tools.md#one-tool-or-41)

### Gemini アプリでサーバーを追加できない、または使えない

**対処法：** 利用条件、HTTPS アドレス、ペアリングコード、認可の順に確認します。**原因：** Google は現在、カスタム MCP アプリを、米国内・18 歳以上・個人の Google アカウント・History（履歴）がオン・Gemini が英語設定のユーザーに限定しています。また、アプリは Google のサーバーから接続するため、公開された `https://…/mcp` アドレスが必要です。**詳細：** [Gemini アプリから MCP サーバーに接続できない](./gemini-app-connection.md)

### `invalid_token` 付きの `401` が返る、またはリモートクライアントで再サインインを求められる

**対処法：** クライアントにもう一度サインインさせ、ローカルコンソールに表示されている現在のペアリングコードを入力します。**原因：** アクセストークンがない、期限切れ（12 時間後）、取り消し済み、または不明な場合、`/mcp` は `401` を返します。たとえば `oauth\store.json` を削除した後や、別のデータフォルダーを使った場合です。古いリフレッシュトークンは、それに対して発行された新しいペアがさらに更新されるか取り消されるまでは、もう一度受け付けられます（クライアントシークレットを持たないクライアントは 60 秒まで）。それを過ぎると `invalid_grant`（`refresh_token already rotated, or its grace window is over`）で拒否されます。**詳細：** [OAuth のエラー](../reference/error-codes.md#oauth-errors)、[リモート認証](../concepts/remote-auth.md#token-lifetimes-and-storage)

## 画面と入力

### `Windows gave no picture of the screen (…)`

**対処法：** パソコンのロックを解除し、サインインしているデスクトップセッションでサーバーを実行します。リモートデスクトップで接続している場合は、リモートデスクトップクライアントのウィンドウを元のサイズに戻します。**原因：** 画面のキャプチャには、Windows が描画している、ロックされていない対話型のデスクトップが必要です。ロック画面、リモートデスクトップクライアントのウィンドウを最小化したか閉じた状態、サービスのようにデスクトップのないセッションでは失敗します。このエラーはコード `INTERNAL` とともに返されます。デスクトップを使えるかどうか、使えない場合はその理由は、`status` アクションの `desktop` でわかります。バージョン 2.1.1 以前では、代わりに `BitBlt/GetDIBits captured 0 scanlines` と表示されていました。**詳細：** [画面の読み取り方：キャプチャ](../concepts/observation.md#1-capture)

### `INPUT_BLOCKED: …`

**対処法：** 別のウィンドウを前面に出すか、デスクトップのロックを解除するか、UAC の確認に応答してから、AI にもう一度試させます。**原因：** Windows がマウスやキーボードの入力を通しませんでした。次の 3 つの場合があります。

- `The window in front belongs to '…', which runs with administrator rights, …`：そのようなウィンドウが前面にある間、Windows は、入力の宛先がどこであっても、管理者権限のないプログラムからの入力を捨てます。画面を見ることと、別のウィンドウを[バックグラウンド](../guides/work-in-background.md)で操作することはできます。10 秒間だれもパソコンに触れていなければ、別のウィンドウを指定した操作は、そのウィンドウを自動的に前面に出します。目に見えないウィンドウを前面に残すプログラムもあります。その場合は、ほかのウィンドウをクリックしてください。DeskUse を管理者として起動すればこの制限はなくなりますが、AI が起動するものもすべて管理者として実行されるようになります。
- `Windows did not take the mouse or keyboard input. …`：デスクトップがロックまたは切断されている、UAC の確認が表示されている、またはほかのプログラムが入力をブロックしています。
- `'…' runs with administrator rights, and Windows lets no program without them use its windows. …`：AI が、そのようなプログラムのウィンドウをバックグラウンドで使おうとしました。この手順は自分で行ってください。

**詳細：** [`INPUT_BLOCKED`](../reference/error-codes.md#input_blocked)

### 要素がほとんど、またはまったく見つからない／文字が認識されない

**対処法：** 操作したいアプリを前面に出すか名前で指定して、もう一度観測します。アプリに表示されるコントロールが少ない場合は、`include_ocr: true` を付けて観測するよう AI に頼みます。ほかの言語の文字を読ませるには、その言語をお使いの Windows ユーザーにインストールします。**原因：**

- 観測が読み取るのは前面のウィンドウ、または対象ウィンドウだけで、最大 120 要素、2.5 秒以内です。その背後にあるウィンドウやタスクバーは読み取りません。大きなウィンドウでは、コントロールの名前を指定した `find` のほうが広い範囲を調べます。
- ゲーム、キャンバスで描画するアプリ、独自描画の一部のアプリは、公開するコントロールが少なくなります。その場合は OCR がテキスト行を追加しますが、これは文字の位置であって、コントロールではありません。
- AI が `include_ocr` を省略した場合、OCR が自動で動くのは、UI Automation で見つかった、名前か値を持つ要素が、タイトルバー、メニュー、スクロールバーを除いて 8 個未満のときだけです。`include_ocr: false` で無効になります。
- OCR が認識するのは、お使いの Windows ユーザーにインストールされている言語だけです。`doctor` は `winrt_ocr_available` を報告します。

**詳細：** [UI Automation ツリー](../concepts/observation.md#3-the-ui-automation-tree)、[オフライン OCR](../concepts/observation.md#4-offline-ocr)

### `target_window` を指定した `observe` で画面全体が返される

**対処法：** ウィンドウの `hwnd`（`list_windows` で取得）を使って観測するか、`window_control` の `lock_target` でウィンドウを固定するよう AI に頼みます。**原因：** これは仕様として文書化された動作で、不具合ではありません。`target_window` はウィンドウを前面に出すだけで、キャプチャの対象はモニター全体のままです。`background: true` を付けると、そのウィンドウだけになります。**詳細：** [キャプチャ](../concepts/observation.md#1-capture)、[`desktop_observe`](../reference/tools.md#desktop_observe)

### `ELEMENT_NOT_FOUND`、`STALE_ELEMENT`、`STALE_OBSERVATION_ID`

**対処法：** モデルがもう一度観測するか、`find` でコントロールを名前で指定すれば解決します。あなたが何かをする必要はありません。**原因：** 考えられるのは次の 3 つです。`find` で指定した名前のものがウィンドウの中にない（`ELEMENT_NOT_FOUND: Nothing in window '…' (…) says '…'.`）、指定した名前が閉じているメニューの項目のものである（メッセージにそう示されます。モデルは `menu` を使う必要があります）、要素の番号がもう使えない。番号は、1 回の観測に属するものです。サーバーは、次のような `element_id` を拒否します。その観測にない番号（`ELEMENT_NOT_FOUND: SoM element_id=<n> not found in latest observation.`）、60 秒より古い観測の番号、なくなったか完全に覆われているコントロールの番号（`STALE_ELEMENT`。通常は `call observe again.` で終わる）、サーバーがもう保持していない観測の番号（保持するのは直近の 24 件）です。対象を指定しない `type` の呼び出しは、キーボードフォーカスのあるコントロールを UI Automation が答えられないとき、`STALE_ELEMENT`（`Could not check which control has the keyboard focus before typing (…); refusing to type into an unverified control.`）で終わります。UI Automation が時間内に応答しなかった、エラーを返した、またはそのコントロールがパスワード欄かどうかを読み取れなかった場合です。モデルが要素の番号か位置でその欄を指定すれば解決します。特定のアプリで繰り返し起きる場合は、一度あなた自身がその欄をクリックしてください。**詳細：** [`STALE_ELEMENT`](../reference/error-codes.md#stale_element)、[`ELEMENT_NOT_FOUND`](../reference/error-codes.md#element_not_found)、[`STALE_OBSERVATION_ID`](../reference/error-codes.md#stale_observation_id)

### `FOCUS_FAILED`

**対処法：** 対象のウィンドウを元に戻す（最小化を解除する）か 1 回クリックし、フォーカスを奪ったままのダイアログを閉じてから、正確な `target_window` または `hwnd` を指定して再試行するよう AI に頼みます。**原因：** サーバーは、正しいウィンドウが前面にあることを確認できない限り、入力を送りません。代表的なメッセージは次のとおりです。

- `No visible window matched target_window='<text>'. Call list_windows to inspect available windows.`
- `Failed to bring target window '…' (…, hwnd=…) to foreground; refusing to send blind input.`
- `Refusing keyboard input into AI host browser '…' (…) without explicit target_window or hwnd.` 前面のブラウザーウィンドウに AI のチャットが表示されている（タイトルに Gemini、Google AI Studio、Claude、ChatGPT のいずれかが含まれる）ため、AI が対象を指定しない限り、サーバーはそこに入力しません。「メモ帳で … と入力して」のように、プロンプトで対象を指定してください。

**詳細：** [`FOCUS_FAILED`](../reference/error-codes.md#focus_failed)

### `AMBIGUOUS: Multiple windows matched target_window=…`

**対処法：** モデルが、メッセージにある候補のうち正しいものの `hwnd`、またはタイトルのより長い部分を使って再試行すれば解決します。**原因：** `target_window` が、表示されている複数のウィンドウに一致しました。メッセージには最大 6 つの候補が表示されます。**詳細：** [`AMBIGUOUS`](../reference/error-codes.md#ambiguous)

### `AMBIGUOUS: … controls fit '…' in window '…'`

**対処法：** モデルが、`nth`、`near`（隣にあるテキスト）、`role`、または名前のより長い部分を使って、どれを指すのかを示せば解決します。**原因：** `find` に指定した名前に、複数のコントロールが同じ程度に当てはまりました。たとえば、すべての行に「Delete」ボタンがある場合です。何もクリックされていません。コントロールは、結果の 2 つ目の部分に番号付きで一覧になっています。**詳細：** [コントロールを名前で指定する](../concepts/observation.md#naming-a-control-instead)、[`AMBIGUOUS`](../reference/error-codes.md#ambiguous)

### `TIMEOUT: Waited … s: …`

**対処法：** モデルは、代わりに何が表示されているかを画面で確かめ、プログラムがまだ処理中の場合にだけ、より長く待つ必要があります（`timeout_ms`、最大 30 秒）。**原因：** `wait` が、待っていたものが現れないまま終わりました。バージョン 2.1.1 以前では、こうした呼び出しは `matched: false` の付いた成功として扱われていましたが、現在はエラーになり、バッチはそこで止まります。メッセージの続きが `The program did not answer, or its text could not be read.` の場合、待っていたことが起きたかどうかを DeskUse は判断できませんでした。ほかのウィンドウがブラウザーを完全に覆っているという内容なら、ブラウザーの一部が細く見えるようにしてください。動画は動きが収まらないため、`until: "rest"` による待機は終わりません。

`TIMEOUT: Another AI app has been using this desktop for 45 s, so nothing was done. …` は別のケースです。複数のアプリが DeskUse を使っていて、マウスとキーボードを使えるのは一度に 1 つだけです。もう一方のアプリが終わるまで待つか、そのタスクを止めてください。もう一方のアプリがあなたの承認を待っている場合は、その確認に答えてください。**詳細：** [`TIMEOUT`](../reference/error-codes.md#timeout)

### `NOT_SUPPORTED: … cannot be done in the background, so nothing was done. …`

**対処法：** 何もする必要はありません。モデルが `background: false` を付けて呼び出し直すと、ウィンドウが前面に出ます。前面のウィンドウを替えたくない場合は、この手順を自分で行ってください。**原因：** AI はあなたのウィンドウの後ろにあるウィンドウで作業していて、しようとしたことは実際の入力でしかできません。たとえば、ドラッグや右クリックです。Windows が描くメニューの場合、メッセージは `This menu opens only in the window in front, …` になります。このときモデルは、バックグラウンドでも使える `menu` で項目を指定します。**詳細：** [できないこと](../guides/work-in-background.md#what-it-cannot-do)、[`NOT_SUPPORTED`](../reference/error-codes.md#not_supported)

### ブラウザーの画像が古い

**対処法：** ブラウザーの一部が細く見えるようにウィンドウを動かすか、AI にブラウザーを前面に出させます。**原因：** ブラウザーや、ブラウザーを土台にしたアプリは、ほかのウィンドウに完全に隠れている間は描画を止めます。バックグラウンドで作業する AI には最後に描かれた画像が届き、結果の `note` でそのことが示されます。Chrome の場合、[Chrome 拡張機能](../guides/chrome-extension.md)ならこの制限なしで使えます。**詳細：** [制限](../guides/work-in-background.md#limits)

### AI がプログラムを見ることはできるのに、クリックできない

**対処法：** ボタンに書かれているテキストを名前で指定するか、スクリーンショット上の位置を使うよう AI に頼みます。**原因：** すべてを自分で描画し、UI Automation に何も伝えないプログラムがあります。そのテキストは OCR で見つけ、書かれている場所をクリックします。テキストのない記号は、位置でしかクリックできません。**詳細：** [オフライン OCR](../concepts/observation.md#4-offline-ocr)、[既知の制限](./known-limitations.md#works-only-under-conditions)

### スクリーンショットの一部が黒い領域で覆われる

**対処法：** パスワードマネージャーを閉じるか最小化するか、AI が操作しているウィンドウから離れた場所に移動します。**原因：** 機密ウィンドウは、見えている部分が黒塗りにされます。ターミナル、透明なウィンドウ、開いたばかりのウィンドウの背後にあるものも、透けて見える可能性があるため黒塗りにされます。**詳細：** [機密ウィンドウ](../concepts/observation.md#2-sensitive-windows)

## 停止・一時停止・拒否

### `USER_CONTROL: Physical mouse or keyboard input detected …`

**対処法：** 画面上部のステータス表示、ローカルコンソール、トレイメニューのいずれかで再開するか、マウスとキーボードから 10 秒間手を離します。**原因：** AI がクリックや入力をしている最中にあなたがマウスやキーボードを使ったため、AI が操作を中断しました。制御は、入力が 10 秒間なければ自動的に戻ります。ただし、短い間に 2 回割り込んだ場合、`control_guard.resume_after_idle_sec` が `0` の場合、ステータス表示をオフにしている場合は戻りません。メッセージに `the person is typing or moving the mouse` とある場合や、あなたが別の AI アプリのために何かをしているとある場合は、アクションが届いたときにあなたがパソコンを使っていただけです。一時停止はしておらず、AI はそのままもう一度試せます。**詳細：** [ユーザー操作優先](../concepts/human-control.md#human-yield)、[`USER_CONTROL`](../reference/error-codes.md#user_control)

### `CONTROL_RETURNED: The person used the PC …`

**対処法：** 何もする必要はありません。モデルが画面を見直して続ければ解決します。**原因：** あなたがアクションに割り込んだ後に入力をやめたため、制御が AI に戻りました。アクションは実行されなかったか、最後までは実行されていません。**詳細：** [`CONTROL_RETURNED`](../reference/error-codes.md#control_returned)

### `LOOK_ONLY: The person lets the AI look, but not change anything …`

**対処法：** AI に操作させたい場合は、トレイメニューか、コンソールの**設定**画面で**見るだけで操作しない**をオフにします。トレイアイコンがない場合は、`config.json` で `control_guard.look_only` を `false` にして、サーバーを再起動します。**原因：** この設定では、AI は画面を見て、ファイル、文書、ウェブページを読めますが、何かを変更する操作はすべて拒否されます。マウス、キーボード、ウィンドウ、プログラム、コマンド、ファイル、クリップボード、ブラウザーが対象です。オンにすると、デスクトップ上のすべての DeskUse で有効になります。オフにする操作が届くのは、同じ `deskuse.exe` ファイルから動いているサーバーだけです。あるアプリでまだこのエラーが出る場合は、そのアプリを再起動してください。**詳細：** [閲覧のみ](../concepts/human-control.md#look-only)、[`LOOK_ONLY`](../reference/error-codes.md#look_only)

### マウスを使っても AI が気づかない

**対処法：** リモート操作ソフトや入力補助ツールを通じてパソコンを使っている場合は、コンソールの**設定**画面で**リモート操作も自分の入力とみなす**をオンにします。すぐに有効になります。コンソールがない場合は、`config.json` で `control_guard.count_remote_input` を `true` にして、サーバーを再起動します。**原因：** ほかのプログラムが送る入力は、既定ではあなたの入力と見なされません。また、AI が画面を見ているだけのとき、シェルコマンドを実行しているとき、バックグラウンドで作業しているとき（ステータス表示が「バックグラウンド」で始まります）は、あなたの入力に効果はありません。<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> なら、これらも止められます。`--no-guards` を付けている場合は、あなたの操作に気づくしくみがありません。**詳細：** [リモート操作ソフト](../concepts/human-control.md#remote-control-software-and-input-aids)

### ポインター、光る縁、ステータス表示が見えない

**対処法：** コンソールの**設定**画面の**デスクトップの表示**、または `config.json` の `control_guard.overlay` の各キーと `enable_amber_border`、そしてサーバーを `--no-guards` 付きで起動していないことを確認します。**原因：** オーバーレイが描かれるのは、AI がデスクトップを操作している間と、その後の 12 秒間だけです。シェル、ファイル、`browser_*` のアクションは表示されず、ゲストモードではゲストの中で起きていることも表示されません。AI がバックグラウンドで作業している間は、ステータス表示だけが出ます。画面の録画や共有した画面には、`control_guard.overlay.show_in_recordings` を有効にしないかぎり、意図的に写らないようになっています。**詳細：** [ライブオーバーレイ](../concepts/human-control.md#the-live-overlay)

### `EMERGENCY_STOPPED: Global kill switch is active. Reset emergency stop before resuming.`

**対処法：** AI に続けさせたいときは、ステータス表示かローカルコンソールで**再開**を押すか、トレイメニューで **AI 制御を再開**を選びます。どれか 1 つで再開すれば、まとめて停止したすべてのアプリが再開します。ステータス表示は 30 秒後に消えますが、AI が何かをしようとするとまた現れます。ステータス表示をオフにしていて、トレイアイコンもない場合は、`deskuse.exe serve --tunnel none` を起動し、そのトレイメニューで **AI 制御を再開**を選びます。停止した DeskUse がほかに動いている間は、クライアントを再起動しただけでは再開しません。**原因：** 誰かが <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> か <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd> を押したか、コンソールの**停止**かトレイの**緊急停止**を選んだか（いずれもデスクトップ上のすべての DeskUse が止まります）、ステータス表示の**停止**を押しました（止まるのはその 1 つだけです）。停止中に起動したサーバーも、停止した状態になります。`desktop_status`（`status` アクション）以外のすべてのツールが拒否され、AI のシェルセッションは終了しています。再開するためのショートカットキーはありません。**詳細：** [緊急停止](../concepts/human-control.md#emergency-stop)

### `HUMAN_TAKEOVER: User manually took over desktop control.`

**対処法：** 手作業で行う手順を済ませてから、ステータス表示かローカルコンソールで**再開**を押すか、トレイメニューで **AI 制御を再開**を選びます。**原因：** あなたがコンソールで**一時停止**を選んだか、トレイで **AI を一時停止**を選んだか、AI が `request_human` で操作をあなたに引き渡しました（パスワード、CAPTCHA、支払いのため）。**詳細：** [手動操作への切り替え](../concepts/human-control.md#human-takeover)

### <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押しても何も起きない

**対処法：** コンソールの**停止**かトレイの**緊急停止**を使うか、AI がクリックや入力をしている最中にマウスを動かして、現れたステータス表示の**停止**を押します。そのうえで、どのプログラムがこのショートカットキーを使っているかを調べ、そのプログラムを閉じるか、別のキーを割り当てます。DeskUse は 5 秒ごとに、このショートカットキーを Windows に要求し直すため、再起動は不要です。**原因：** Windows は、1 つのショートカットキーを 1 つのプログラムにしか割り当てません。DeskUse が複数動いている場合は共有され、そのうち 1 つが受け取って停止をほかに伝えます。DeskUse 以外のプログラムや、バージョン 2.1.1 以前の DeskUse が使っている場合、このキーで AI を止められるのは、AI の作業中（実行中のコマンドが終わるまでを含みます）と、最後の操作のあとの 1 分間だけです（`control_guard.enable_human_yield: false` の場合は、まったく止められません）。このとき、コンソールには「Ctrl+Alt+F12 は別のプログラムが使っています。ここでは AI の作業中だけ停止できます。」と表示され、起動時のバナーの `Emergency Stop` の行にも同じことが示されます。`control_guard.enable_global_hotkey: false` ではショートカットキーが無効になり、`--no-guards` を付けて起動したサーバーは、どのショートカットキーでも止まりません。**詳細：** [緊急停止の制限](../concepts/human-control.md#emergency-stop)、[stdio モードの制限](../clients/index.md#limits-of-stdio-mode)

### `APPROVAL_TIMEOUT: User approval timed out after 60s (fail-closed).`

**対処法：** Windows ダイアログまたはコンソールのカードに 60 秒以内に応答します。DeskUse を stdio で起動するクライアントでダイアログがまったく表示されない場合は、引数から `--no-native-dialog` を取り除きます。**原因：** 厳格承認モードでは、高リスクの操作は人の応答を待ち、`default_approval_timeout_sec`（60 秒）が過ぎると拒否されます。stdio で起動したサーバーにはコンソールがないため、`--no-native-dialog` を付けていると、こうした操作はすべてこの結果になります。**詳細：** [厳格承認モード](../guides/strict-approvals.md#how-you-answer)、[`APPROVAL_TIMEOUT`](../reference/error-codes.md#approval_timeout)

### 厳格承認モードなのに確認が表示されない

**対処法：** サーバーをどのように起動したか、どの操作だったかを確認します。**原因：**

- `.vbs` と `.bat` のランチャーや自動起動は、`--strict-approvals` を渡しません。代わりに `config.json` で `"autonomous_mode": false` を設定し、再起動してください。
- `doctor` が表示するのは `config.json` の値で、実行中のサーバーに付けたフラグではありません。
- 確認されるのは高リスク（L3）の操作だけです。ファイルの書き込み、Excel と Word の書き込み機能、リスクパターンに一致しないシェルコマンドは、AI クライアントが起動するものを変更する場合を除いて、確認されることがありません。
- コンソールで**同種の操作を 10 分間許可**と応答すると、10 分間の一時許可が与えられ、一致する操作は確認なしで実行されます。この一時許可は、期限が切れるか、緊急停止、一時停止、またはコンソールの**承認**画面の**確認に戻す**で終了するまで続きます。

**詳細：** [確認なしで実行され続けるもの](../guides/strict-approvals.md#what-still-runs-without-asking)

### `POLICY_DENIED: …`

**対処法：** コロンの後に書かれた理由を読みます。正当な操作で、ルールが組み込みのものでなければ、`policy.yaml` または `config.json` を変更します。**原因：** 操作が常に拒否されるルールか固定のガードに該当し、実行されませんでした。設定で解決できるメッセージは次の 3 つです。

- `Exceeded action rate limit (300 actions/min).`：1 分間に、ポリシーチェックの対象となる操作が `max_actions_per_minute` を超えました。しばらく待つか、`policy.yaml` で上限を変更します。
- `tool group '<group>' is disabled in config.json`：対応する `system_tools.enable_*` キーを `true` にして、再起動します。
- `Switching to '<mode>' is refused: no guest agent has been configured by the person at the PC (…)`：`switch_mode` で `sandbox` または `hyperv` に切り替えるには、あなたが用意したゲストエージェントが必要です。`isolation.guest_agent_host` にゲストエージェントを動かしている VM のアドレスを設定し（または `isolation.default_mode` にゲストのモードを設定し）、再起動します。[仮想マシンで実行する](../guides/run-in-a-vm.md#option-3-gui-actions-only-through-the-guest-agent)を参照してください。

**詳細：** [`POLICY_DENIED`](../reference/error-codes.md#policy_denied)、[ポリシーのカスタマイズ](../guides/customize-policy.md)

### `policy.yaml` や `config.json` の変更が反映されない

**対処法：** `config.json` を編集した後は、サーバーを再起動します。または、コンソールで設定を変更します。再起動が必要な設定には、その旨が表示されます。`policy.yaml` については、ファイルが正しい YAML であることと、`doctor` が `policy_path` として表示するファイルを編集したことを確認します。**原因：** サーバーは `config.json` の変更を監視しておらず、起動時に読み込みます。`policy.yaml` は更新日時が変わると再読み込みされますが、解析に失敗したファイルはエラーを出さずに無視され、以前のポリシーが有効なままになります。それが報告されるのは再起動したときだけで、`failed parsing policy YAML at …` と表示されます。不正な正規表現は、ログに警告を出してスキップされます。一部の一覧にある同梱の項目は読み込みのたびに追加し直されるため、削除しても効果はありません。**詳細：** [変更が反映されるしくみ](../guides/customize-policy.md#how-changes-are-picked-up)、[削除できないもの](../guides/customize-policy.md#what-you-cannot-remove)

## トンネルとリモートアクセス

以下の見出しにあるフェーズ名は、起動時のバナーの `Tunnel Status` の行と、状態 API に出る値です。コンソールでは同じ状態を言葉で表示します。**接続**画面には、3 つのフェーズに応じて「セットアップ：手順 1 / 3」「手順 2 / 3」「手順 3 / 3」と表示され、**設定**画面と**診断**画面の**公開アドレス**には、たとえば「Tailscale Funnel（同梱サイドカー） · サインイン待ち」のように表示されます。

### トンネルが Tailscale へのサインイン待ちになる（`needs_login`）

**対処法：** コンソールの「公開アドレスのセットアップ」で **Tailscale にサインイン**を選ぶか、起動時のバナーにある `Action Link` の行のリンクを開いて、Tailscale にサインインします。**原因：** 同梱のサイドカーは新しい Tailscale ノードなので、Tailscale アカウントへの最初の 1 回のサインインが必要です。`--silent` や `--no-auto-open-login` を付けていると、ブラウザーは自動では開きません。インストールされているのに動いていない Tailscale クライアントも、サインインが必要と報告します。**詳細：** [同梱のサイドカーで設定する](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar)

### トンネルが Funnel の有効化待ちになる（`needs_funnel_enable`）

**対処法：** コンソールで **Tailscale のページを開く**を選ぶか、ターミナルで `[DeskUse] Enable Funnel for your tailnet (needed once):`（日本語表示では「[DeskUse] tailnet の Funnel を有効にしてください（初回のみ）:」）の後に表示されるリンクを開いて、tailnet で Funnel を承認します。tailnet のポリシーを変更するには、その tailnet の Owner、Admin、Network admin のいずれかである必要があります。**原因：** Tailscale では、ノードがアドレスを公開する前に、MagicDNS、HTTPS 証明書、`funnel` 属性が必要です。サーバーは、Funnel が使えるようになるまで数秒ごとに再確認します。**詳細：** [リモートアクセスの手順 4](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar)

### トンネルが `issuing_cert` のまま進まない

**対処法：** サーバーを動かしたまま待ち、準備完了と表示されたら、別のデバイスからアドレスを確認します。Tailscale によると、新しい公開 DNS レコードの反映には最大 10 分かかることがあります。**原因：** サイドカーはアドレスを準備完了と報告する前に HTTPS 証明書を要求し、要求に失敗すると待ち時間を延ばしながら再試行します。失敗が続く場合は、サイドカーから渡されたエラーがコンソールに表示されるので、それを報告に含めてください。**詳細：** [リモートアクセス](../guides/remote-access.md#set-it-up-with-the-bundled-sidecar)

### サーバーを起動したら、インストール済みの Tailscale クライアントの Funnel が有効になった

**対処法：** 公開アドレスが不要なら `--tunnel none`、同梱のサイドカーを使いたいなら `--tunnel tsnet` を付けて起動します。この選択を固定するには `deskuse.exe config --tunnel-mode <mode>` を使います。**原因：** 既定のモード `auto` では、動いている Tailscale クライアントがサイドカーより優先され、サーバーはそのクライアントで `tailscale funnel --bg http://127.0.0.1:18765` を実行して、ポート 443 にある既存の Funnel を置き換えます。正常に終了するときには、その Funnel を再び無効にします。**詳細：** [`auto` がトンネルを選ぶしくみ](../guides/remote-access.md#how-auto-chooses-a-tunnel)、[無効にする](../guides/remote-access.md#turn-it-off)

### 再起動したら公開 URL が変わった

**対処法：** 変わらないアドレス（Tailscale、または Cloudflare の名前付きトンネル）を使い、新しい URL でリモートクライアントにサーバーを追加し直します。**原因：** Cloudflare のクイックトンネル（`--tunnel quick`、または `auto` の最後の選択肢）は、起動するたびに新しい `*.trycloudflare.com` アドレスを取得します。**詳細：** [Cloudflare のクイックトンネル](../guides/cloudflare-tunnel.md#quick-tunnel)

## Chrome、ファイル、文書

### `Chrome CDP unreachable at … (launch Chrome with --remote-debugging-port=9222)`

**対処法：** `--remote-debugging-port=9222` と別の `--user-data-dir` を付けて Chrome を自分で起動し、`doctor` に `chrome_cdp_reachable: true` と表示されることを確認します。**原因：** 3 つの Chrome 用アクションには、`system_tools.chrome_cdp_url` でデバッグ用ポートを開いている Chrome が必要で、サーバーが Chrome をそのように起動することはありません。Chrome 136 以降では、既定のプロファイルフォルダーに対してはこのポートが無視されます。**詳細：** [デバッグ用ポートを付けて Chrome を起動する](../guides/chrome-cdp.md#start-chrome-with-a-debugging-port)

### `no open Chrome page tabs found`

**対処法：** デバッグ用ポートを開いて動いている Chrome で、通常のタブを開きます。**原因：** Chrome 用のアクションはページのタブを対象に動作し、サーバー自身のコンソールや認可ページを表示しているタブは対象から除かれます。**詳細：** [Chrome のトラブルシューティング](../guides/chrome-cdp.md#troubleshooting)

### `INVALID_PARAMS: '…' is … bytes; this reader accepts files of at most … bytes`

**対処法：** ファイルを分割するか、より小さなファイルに書き出します（たとえば、1 つのシートを CSV として保存します）。または、ファイルをそのアプリケーションで開き、AI に画面操作のアクションを使わせます。**原因：** 文書の読み取り機能は、64 MiB を超える Word やスプレッドシートのファイルと 256 MiB を超える PDF を、解析する前に拒否します。ほかのメッセージには、上限に達した項目が示されます。たとえば zip のエントリー数、展開後のサイズ、使用範囲が 5,000,000 セルを超えるシートに対する `sheet '<name>' spans <n> cells …` などです。**詳細：** [Excel、Word、PDF、CSV の制限](../guides/office-documents.md#limits)

## それでも解決しないときは

`doctor` の出力、バージョン（`deskuse.exe --version`）、使っているクライアント、正確なメッセージをまとめ、トークン、ペアリングコード、公開 URL を取り除いてから、[質問と不具合報告の方法](./support.md)の手順に従ってください。その前に[既知の制限](./known-limitations.md)も確認してください。一部の動作は、不具合ではなく文書化済みの制限です。

関連：[よくある質問](./faq.md) · [エラーコード](../reference/error-codes.md) · [クイックスタート](../start/quickstart.md) · [ヘルプの概要](./index.md)
