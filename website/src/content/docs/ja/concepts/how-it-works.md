---
title: "DeskUse のしくみ"
description: "Windows を操作する MCP サーバーの内部。トランスポート、安全チェック、UI Automation・Set-of-Mark・OCR による観測、フォールバック付きの入力、結果の返却。"
sidebar:
  order: 20
---

DeskUse は Windows 向けの MCP サーバーです（MCP は、AI クライアントがツールを呼び出すためのプロトコルです）。AI クライアントが stdio または HTTPS でツール呼び出しを送ると、サーバーはそれを決まった順序の安全チェックに通し、画面を観測するか、UI Automation、実際の入力、シェル、ファイル、Chrome を使って操作し、結果を返します。次に何をするかは、AI クライアント側のモデルが決めます。

サーバーは何も計画せず、何も判断しません。求められたときに観測と操作を行い、チェックとポリシーが許可しないものを拒否するだけです。このページでは 1 回の呼び出しをコードに沿って追いかけ、各部分がどこにあり、何を守っているのかを判断できるようにします。

:::caution[承認は既定で無効です]
既定では、サーバーは高リスクの操作もあなたに確認せずに実行します（`autonomous_mode` が `true`）。拒否されるのは「常に拒否」の一覧にある操作だけです。先に確認してほしい場合は、`--strict-approvals` を付けて起動してください。[セキュリティモデル](./security-model.md)を参照してください。
:::

## ループ

1. **観測。** AI が `observe` を呼び出します。サーバーは、番号マーク付きのスクリーンショットと要素の一覧を返します（[画面の読み取り方](./observation.md)）。コントロールに何と書かれているかがわかっていれば、モデルはこのステップを省きます。
2. **判断。** AI クライアント側のモデルがアクションを選びます。たとえば「要素 7 をクリック」や「保存をクリック」です。これは DeskUse の外で行われます。
3. **実行。** AI が `click`、`type`、`hotkey` などを呼び出すか、シェル、ファイル、文書、ブラウザーのアクションを呼び出します。サーバーはチェックを行ってから操作し、画面の動きが収まるのを待って、新しいスクリーンショットを添付します。
4. **確認。** モデルは新しいスクリーンショットを見て次に進むか、もう一度観測します。

複数のアクションを 1 回の呼び出しにまとめることもできます（`batch`、最大 50 ステップ）。ステップとステップの間では、画面が反応するのを少し待ちます。ステップで指定されたものがまだなければ、現れるのを待ちます。また使うステップは、[レシピ](../guides/recipes.md)として残しておけます。

既定では、AI クライアントに見えるのは統合ツール `deskuse` の 1 つだけで、アクション名（`action: "observe"`）を渡して使います。`--full-tools` を付けると、サーバーは 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧に出します。どちらのモードでも同じコードが動きます。[ツールリファレンス](../reference/tools.md)を参照してください。

## アーキテクチャ

![1 回のツール呼び出しを示す図。AI クライアントは、stdio で、または OAuth を使った HTTPS で任意のトンネルを経由して、あなたのパソコン上の MCP サーバーに接続する。呼び出しはチェック（停止状態、あなたの直前の入力、ウィンドウのフォーカス、要素がまだ有効か）とポリシー（常に拒否、確認、実行）を通る。許可された呼び出しは、デスクトップ（見る：スクリーンショット、UI Automation、OCR、番号マーク。操作する：まず UI Automation、次にウィンドウメッセージ、次にマウスとキーボード）か、シェル、ファイル、文書、Chrome に進む。結果とスクリーンショットがクライアントに返る。あなたの行には、緊急停止の Ctrl+Alt+F12、ペアリング・承認・再開のためのコンソールとトレイ、そしてあなたのマウスやキーボードの操作による一時停止がある。](../../../../assets/docs/concepts/how-it-works.png)

*スクリーンショットではなく説明用の図です。簡略化しています。あなた自身のマウスやキーボードの入力で AI が一時停止するのは、AI が入力を送っている間だけです（あなたの入力の直後は、次の入力操作は、入力が 1.5 秒間止まるまで待ちます）。また、破線で示しているとおり、図の「asks」（確認）がプロンプトになるのは `--strict-approvals` を付けた場合だけです。*

### トランスポート

どちらのトランスポートも、同じ JSON-RPC ディスパッチャーと同じツールレジストリを使います。ツールレジストリは、起動時に `config.json` から一度だけ構築されます。クライアントの種類によって、一覧に出るツールが変わることはありません。

| | stdio | Streamable HTTP |
| --- | --- | --- |
| 起動するのは | AI クライアント（`deskuse.exe serve --stdio` で起動） | あなた（ダブルクリック、ランチャー、自動起動、または `serve`） |
| 通信形式 | 標準入力と標準出力で、1 行に 1 つの JSON-RPC メッセージまたはバッチ。ログは標準エラー出力 | 既定では `127.0.0.1:18765` への `POST /mcp`。応答は JSON。`GET /mcp` は 405 を返す（サーバーから開始するストリームはない） |
| 認証 | なし（クライアントがプロセスを起動したため） | ベアラートークン：OAuth のアクセストークン、またはループバックへの直接の接続ではローカルベアラートークン |
| 公開アドレス | なし | 任意のトンネル：同梱の `deskuse-tsfunnel.exe` サイドカー（Tailscale Funnel）、インストール済みの Tailscale クライアント、または `cloudflared` |
| コンソール、トレイ、ペアリングコード | なし | あり |
| `--strict-approvals` での承認プロンプト | Windows ダイアログ | Windows ダイアログとコンソールのカード |
| 複数の呼び出しが同時に来たとき | ツール呼び出しは 1 つずつ順に実行。その間も、ほかのリクエストには応答する | 並行して実行。デスクトップに対するアクションは互いに待つ |
| 複数のサーバーの同時実行 | できる。サーバーを起動するアプリごとに 1 つ | `config.json` ごとに 1 つ |
| 緊急停止のショートカットキー、あなたの入力による一時停止、ライブオーバーレイ | あり（`--no-guards` を付けた場合を除く） | あり（`--no-guards` を付けた場合を除く） |
| コード | `crates/winuse-mcp/src/stdio.rs` | `crates/winuse-mcp/src/http_server.rs`、`tunnel.rs`。OAuth は `crates/winuse-security/src/oauth.rs` |

MCP プロトコルのバージョンは `2024-11-05`、`2025-03-26`、`2025-06-18` を受け付けます。サーバーが提供するのはツールだけで、リソースとプロンプトの一覧は空です。リモートアクセス、OAuth、ペアリングコードについては、[リモート認証](./remote-auth.md)と[リモートアクセス](../guides/remote-access.md)で説明しています。HTTP のルートの一覧は [HTTP リファレンス](../reference/http-api.md)にあります。

## 操作の前のチェック

`click` のような、GUI に変更を加えるアクションは、次のチェックをこの順序で通ります。最初に失敗したチェックで、呼び出しはエラーコードとともに止まり、クリックも入力も行われません。

| # | チェック | 失敗したときのエラー | コード上の場所 |
| --- | --- | --- | --- |
| 0 | デスクトップに対するアクションは、同時に 1 つしか実行されない。マウス、キーボード、ウィンドウ、クリップボードを使うアクションは、ほかのアプリの DeskUse サーバーが使い終わるのも最大 45 秒待つ（[一度に 1 つずつ](./human-control.md#in-stdio-mode-and-with-several-ai-apps)） | `TIMEOUT` | `ToolRegistry::desktop`、`crates/winuse-mcp/src/tools.rs`。`take_turn`、`crates/winuse-win32/src/neighbours.rs` |
| 1 | AI が見るだけでなく、変更してもよい設定になっている | `LOOK_ONLY` | `only_reads`、`tools.rs`。`RuntimeState::ensure_may_touch`、`crates/winuse-common/src/state.rs` |
| 2 | エンジンが停止中でも手動操作中でもない。自動的に終わる一時停止は、最大 45 秒待つ | `EMERGENCY_STOPPED`、`HUMAN_TAKEOVER`、`USER_CONTROL`、`CONTROL_RETURNED` | `RuntimeState::ensure_can_act`、`state.rs`。`ToolRegistry::call`、`tools.rs` |
| 3 | あなたが 1.5 秒間マウスやキーボードを使っていない。足りない時間は、最大約 4 秒まで待つ（`click`、`move`、`type`、`hotkey`、`scroll`、`drag` のみ） | `USER_CONTROL` | `wait_for_the_person`、`tools/desktop.rs` |
| 4 | `observation_id` と `element_id` が存在し、新しい | `STALE_OBSERVATION_ID`、`ELEMENT_NOT_FOUND` | `aim`、`tools/aim.rs` |
| 5 | `target_window` がちょうど 1 つのウィンドウに一致し（直前の操作でまだ開いている途中のウィンドウは待つ）、そのウィンドウが前面に出され、確認される。対象が指定されていない場合、AI チャットのブラウザータブへのキーボード入力は拒否される | `AMBIGUOUS`、`FOCUS_FAILED`、`WINDOW_NOT_FOUND` | `ensure_target_window_foreground`、`tools/desktop.rs`。`is_ai_host_browser_window`、`crates/winuse-win32/src/dpi.rs` |
| 6 | `find` で指定されたコントロールがあり、最もよく当てはまるものがちょうど 1 つである。直前の操作でこれから現れるかもしれないものや、まだ淡色表示のものは、その操作から 2.5 秒後まで待つ | `ELEMENT_NOT_FOUND`、`AMBIGUOUS` | `find_one`、`tools/find.rs` |
| 7 | 対象の位置が実在するモニター上にあり、ほかのウィンドウに覆われておらず、その位置にある現在の要素が番号付きの要素とまだ一致している。移動したコントロールは探し直され、一部が覆われているコントロールは見えている部分が使われる。その位置が、現在はサーバー自身のウィンドウか機密ウィンドウの中にある場合、呼び出しは現在の要素を比較する前に拒否される | `INVALID_PARAMS`、`STALE_ELEMENT`、`POLICY_DENIED` | `aim_at_control`、`tools/aim.rs`。`validate_element_freshness`、`tools/desktop.rs` |
| 8 | 対象がサーバー自身のウィンドウ（コンソール、サインインページ、認可ページとエラーページ、承認ダイアログ、HTTP モードでのサーバーのターミナル、そのほかタイトルに `DeskUse · ` を含むすべてのウィンドウ。およびトレイ）ではない | `POLICY_DENIED` | `ensure_not_self_or_control_window`、`tools/desktop.rs` |
| 9 | ポリシーが判定する：許可、確認（高リスク）、拒否。厳格承認モードでは、Enter か Space を含むショートカットキーについて、まずキーボードフォーカスのあるコントロールを UI Automation に問い合わせ、そのコントロールをもとに判定する | `POLICY_DENIED` | `PolicyEngine::evaluate_*`、`crates/winuse-security/src/policy.rs` |
| 10 | 「確認」と判定されたものは、既定では確認なしで実行される。厳格承認モードでは最大 60 秒あなたの応答を待ち、その後チェック 2 と 4〜8 を繰り返す。対象があなたの承認したものでなくなっていれば、何も実行されない | `APPROVAL_DENIED`、`APPROVAL_TIMEOUT`、`STALE_ELEMENT` | `enforce_policy`、`tools.rs`。`aim_again`、`tools/aim.rs`。`ApprovalBroker`、`crates/winuse-security/src/approval.rs` |
| 11 | Windows が実際のマウスとキーボードの入力を通す。管理者として実行中のプログラムが前面にあるときや、デスクトップがロックされているときは通さない | `INPUT_BLOCKED` | `crates/winuse-win32/src/rights.rs`、`input.rs` |

シェル、ファイル、文書、ブラウザーのアクションは、ウィンドウのチェックを省略します。ステップ 1 と 2 を通過し、`config.json` でそのツールグループが有効になっていることを確認します。その後、ほとんどはポリシー（ステップ 9 と 10）に進みます。例外として、`fs_list`、`shell_read`、`shell_kill`、`sys_list_processes`、`browser_list_tabs`、`browser_dom_snapshot` はポリシーを呼び出さず（`browser_dom_snapshot` は、機密タイトルのタブを拒否します）、`browser_scrape` は決まった URL のチェック（`http` か `https` のみ、ループバックアドレスやループバックアドレスに解決されるホスト名は不可）だけを行います。`browser_navigate` は、同じ URL を `launch_app` で開く場合と同じようにポリシーが判定します。使えるのは `http` か `https` だけで、サーバー自身のコンソール、API、OAuth のページは開けず、ループバックアドレスや、ループバックアドレスに解決されるホスト名は高リスクと判定されます。ポリシーレベル L0〜L4 と、各アクションがどのレベルと判定されるかは、[セキュリティモデル](./security-model.md)と[ポリシーリファレンス](../reference/policy.md)にあります。

入力操作の実行中は「制御セッション」が開いています。あなたが物理的なマウスやキーボードで入力すると、操作は終了し、制御が AI に戻るまで、エンジンは「一時停止（ユーザー操作優先）」の状態になります（[AI の操作の確認と停止](./human-control.md)）。これを監視するガードと、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> の緊急停止ショートカットキーは、専用のスレッドで動きます（`DesktopGuardHandle`、`crates/winuse-win32/src/guards.rs`）。同じスレッドが、デスクトップ上のほかのサーバーから伝えられるもの（停止、再開、閲覧のみ、変更された設定）も受け取ります（`neighbours.rs`）。[ライブオーバーレイ](./human-control.md#the-live-overlay)は、別のスレッドで動きます。いま何が起きているかの短い通知（`LiveCue`、`crates/winuse-common/src/live.rs`）を受け取って描くだけで、オーバーレイを待つアクションはありません。

クライアントは、実行中または待機中の[呼び出しを取り消す](./human-control.md#taking-a-call-back)ことができます。その場合、アクションはその時点で終了し、押しているキーとボタンをすべて離します。

## 操作の実行方法

GUI 操作は分離マネージャー（`crates/winuse-isolation/src/lib.rs`）を通ります。既定の `host` モードでは、ホストドライバーが Win32 レイヤーを直接呼び出します。サーバーは、マウスを動かさない方法から先に試します。

| アクション | 試す方法の順序 |
| --- | --- |
| 番号または名前で指定したコントロールのクリック（左クリック 1 回、`modifiers` と `hold_ms` なし、`prefer_cursorless` が有効。これが既定） | 1. UI Automation の `Invoke`、`Toggle`、`SelectionItem`。サブメニューを持つメニュー項目は開き、すでに開いていれば閉じる（カーソルは動かない）。2. 独自のウィンドウハンドルを持つ Win32 のボタンの場合：バックグラウンドのクリックメッセージ。3. `SendInput` による実際のクリック。ステップ 1 がすでに始まってからタイムアウトした場合は、二重クリックを避けるため、フォールバックは試さない |
| 座標によるクリックと、OCR で見つけたテキストのクリック。右クリック、中クリック、ダブルクリック。キーを押しながら、またはボタンを押し続けるクリック | `SendInput` による実際のクリック |
| 番号または名前で指定したコントロールへの入力 | 1. UI Automation の `SetValue`（`press_enter` がなく、欄が空か、`clear_first` でテキストを置き換える場合のみ）。2. 独自のウィンドウハンドルを持つ Win32 の空の入力欄で、`clear_first` がない場合：バックグラウンドの文字メッセージ。3. ウィンドウにフォーカスを移し、コントロールをクリックし、キーボードフォーカスがパスワード欄にないことを確認する。`clear_first` があれば全選択して削除し、なければ末尾に移動してから、`SendInput` で入力する（Enter も） |
| コントロールを指定しない入力 | `x` と `y` が指定されていれば、まずその位置を実際にクリックする。指定されていなければ、まずキーボードフォーカスのあるコントロールをチェックし、パスワード欄への入力は拒否する。その後、フォーカスのあるウィンドウに `SendInput` で入力する |
| ショートカットキー | `SendInput` によるキーの組み合わせ。指定があれば、繰り返すか、押し続ける |
| ポインターの移動 | 実際のポインターを動かし、そこに置いたままにする。自動的に開くメニューやヒントのためのもの |
| スクロール | 可能なら要素に対する UI Automation のスクロール。できなければマウスホイール |
| ドラッグ | 始点から `via` の各点を通って終点までの、実際のマウス移動。ドラッグ中にあなたがマウスやキーボードを使うか、停止するか、手動操作に切り替えると、ボタンを離す |
| アプリや URL の起動、ウィンドウの操作、クリップボード | `crates/winuse-win32/src/input.rs` と `dpi.rs` の Win32 呼び出し |

結果には、使われた方法（たとえば `send_input` や UI Automation のコントロールパターン）が示されます。実際の入力を使っている間は、あなたのマウスとキーボードを AI と共有することになります。クリック、スクロール、入力の後、ポインターは元の位置に戻ります（ポリシーの `restore_cursor_after_fallback`）。

シェルセッション（PowerShell、`pwsh`、`cmd`）、ファイルツール、文書の読み取り・書き込み機能は `crates/winuse-sys` にあります。Chrome DevTools のクライアントとウェブスクレイパーは `crates/winuse-browser` にあります。これらは、どの分離モードでも常にホストで実行されます（[分離モード](./isolation-modes.md)）。シェルセッションと追跡対象の起動は、緊急停止、手動操作への切り替え、終了処理のときに終了できるよう、Windows のジョブオブジェクトに入れられます。これはプロセスを終了させるためのもので、サンドボックスではありません。

## クライアントに返されるもの

ツールの結果はどれも、通常の MCP の結果（`content` のリストと `isError`）です。

- **成功時：** テキスト（JSON）。`observe` と GUI 操作では、加えて画像。画面のテキスト、ウィンドウの一覧、`find` と `read` の結果、クリップボードのテキスト、Chrome のタブの一覧、ブラウザーのページテキストは `<UNTRUSTED_DESKTOP_OBSERVATION>` で囲まれます。ファイル、文書、シェルの出力は囲まれません。
- **GUI 操作の後：** 画面の動きが収まってから撮った新しいスクリーンショット（[判断の方法](./observation.md#the-screenshot-after-each-action)）と、その `observation_id`、`image_size`、`capture_rect`、前面のウィンドウ。`hit` は使われた対象の名前を、`screen` は何かが変わったかどうかと変わった場所を示します。このスクリーンショットでは、機密ウィンドウは黒塗りにされます。パスワード欄が黒塗りにされるのは、UI Automation が時間内に応答した場合か、直前にその欄が検出されていた場合だけです（[詳細](./observation.md#the-screenshot-after-each-action)）。
- **失敗時：** `{"error": "<CODE>", "message": "...", "elapsed_ms": ...}` を含むテキスト項目 1 つと、`isError: true`。1 つの名前に複数のコントロールが当てはまる場合は、信頼できない内容としてマークされた 2 つ目のテキスト項目に、その一覧が入ります。コードの一覧は[エラーコードリファレンス](../reference/error-codes.md)にあります。
- **マスキング：** 要素の名前と値、ウィンドウタイトル、クリップボードの読み取り結果、ファイル・文書・CSV の内容、検索結果、シェルの出力、ブラウザーのページテキスト、スクレイピングしたテキストは、返される前に、ポリシーで定められた形式のシークレットとサーバー自身のシークレット（トークン、キー）がマスキングされます。Chrome のタブのタイトルとアドレスもマスキングされ、Chrome DevTools の WebSocket アドレスはタブの一覧では返されません。ただし AI は、Chrome のデバッグ用のアドレスをタブで開いて読み取ることができます。[プライバシー](./privacy.md)を参照してください。

## DPI と複数モニター

サーバーは物理ピクセル単位で動作します（Per-Monitor DPI Awareness v2）。モデルはスクリーンショットのピクセル単位で座標を送り、サーバーは観測の情報を使って、それを元の座標に戻します。DPI の異なる複数モニターの構成は未検証です。詳しくは[画面の読み取り方](./observation.md#dpi-and-multiple-monitors)をご覧ください。

## メモリ上に保持される状態

`RuntimeState`（`crates/winuse-common/src/state.rs`）は、プロセスのすべての部分で共有されます。保持する内容は次のとおりです。

- エンジンの状態（待機中、実行中、手動操作中、ユーザー操作優先による一時停止中、緊急停止中）、停止がすべてのサーバーに向けたものだったかどうか、AI が閲覧のみかどうか
- 直近 24 件の観測（`element_id` の有効期間は 60 秒）
- 直近 300 件の操作（コンソールに表示される操作ログ）
- 6 桁のペアリングコードとコンソールキー
- トンネルの状態

これらはディスクには書き込まれず、サーバーが停止すると失われます。サーバーのログは標準エラー出力に出ます。ディスク上にあるのは、データフォルダーの `config.json`、`policy.yaml`、OAuth ストア、トンネルの状態、保存した[レシピ](../guides/recipes.md)と、HTTP モードで書き出される `logs\mcp-http.log` と `console-address.txt` だけです。`logs\mcp-http.log` には、MCP と OAuth のエンドポイントへのリクエストが 1 件につき 1 行記録され、引数や結果は含まれません。`console-address.txt` はコンソールのアドレスで、2 回目に起動したときに使われます（[設定リファレンス](../reference/config.md)）。

## クレート構成

ワークスペースは、8 個の Rust クレートと 1 個の Go プログラムで構成されています。

| クレート | 内容 | 依存先 |
| --- | --- | --- |
| `winuse-common` | 設定（`AppConfig`）、実行時の状態、データモデル、エラーコード、UI のテキスト、スキルバンドルのビルダー | ほかのクレートには依存しない |
| `winuse-security` | ポリシーエンジン、承認ブローカー、OAuth 2.1 サーバーとペアリングコード、テキストのマスキング、信頼できない内容のマーカー | `winuse-common` |
| `winuse-win32` | キャプチャ、UI Automation、OCR、番号マーク、入力、DPI とモニター、ガード（ショートカットキー、フック、承認ダイアログ）、1 つのデスクトップ上の複数のサーバーどうしの連絡、ライブオーバーレイ、トレイ、自動起動、多重起動を防ぐロック | `winuse-common`、`winuse-security` |
| `winuse-sys` | シェルセッション、ファイルツール、Excel/Word/PDF/CSV | `winuse-common` |
| `winuse-browser` | Chrome DevTools のクライアント、HTML スクレイパー | `winuse-common` |
| `winuse-isolation` | `IsolationDriver` トレイト、ホストドライバー、ゲストエージェントのドライバー | `winuse-common`、`winuse-security`、`winuse-win32` |
| `winuse-mcp` | ツールの定義とディスパッチ（`tools.rs` と `tools/`）、JSON-RPC（`protocol.rs`）、stdio、HTTP サーバーとコンソール、トンネル、ゲストエージェントのサーバー | 上記すべて |
| `winuse-cli` | `deskuse` バイナリ：コマンドライン、起動時の各部の組み立て（`src/main.rs`） | 上記すべて |
| `sidecars/tsfunnel`（Go） | `deskuse-tsfunnel.exe`：ローカルの HTTP サーバーを Funnel 経由で公開する、組み込みの Tailscale ノード | 独立したプログラム |

コードを読むなら、`crates/winuse-cli/src/main.rs`（各部の起動方法）と、`crates/winuse-mcp/src/tools.rs` および `tools/` 内のファイル（すべてのツールとすべてのチェック）から始めてください。ビルドとテストについては[ソースからビルド](../guides/build-from-source.md)で説明しています。

## 関連ページ

- [しくみと安全性](./index.md)
- [画面の読み取り方](./observation.md)
- [Computer Use とは？](./computer-use.md)
- [セキュリティモデル](./security-model.md)
