---
title: "DeskUse と Windows-MCP の比較"
description: "DeskUse と Windows-MCP の違いを、ランタイム、画面の読み取り、リモート接続、安全モデル、成熟度で比較します。Windows-MCP が先行している点も扱います。"
sidebar:
  label: Windows-MCP との比較
  order: 10
---

Windows-MCP と DeskUse は、どちらも AI クライアントに Windows パソコンを操作させるオープンソースの MCP サーバーです。Windows-MCP は実績があり広く使われている Python 製のサーバーで、DeskUse は新しい Windows ネイティブのプログラムです。DeskUse には、番号マーク、オフライン OCR、公開 HTTPS アドレスを用意する仕組みが組み込まれています。

:::note[この比較の確認状況]
**最終確認日：2026-12-03。** Windows-MCP に関する記述は、同日に読んだ [README](https://github.com/CursorTouch/Windows-MCP)、[リリース](https://github.com/CursorTouch/Windows-MCP/releases)、[Claude のコネクター掲載ページ](https://claude.com/connectors/windows-mcp)、[MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers?search=windows-mcp) に基づきます。DeskUse に関する記述はバージョン 2.2.0 のソースコードに基づきます。「見つからず」は README を読んでも記載が見当たらなかったという意味で、機能がないという意味ではありません。訂正は Issue で歓迎します。
:::

## まとめ

- **Windows-MCP** は、ユーザー層が大きく、Claude のコネクターディレクトリに掲載され、PyPI と MCP Registry でパッケージが公開されており、実際の利用で見つかった多くのエッジケースを README に記載しています。Python 3.14 と `uv` が必要です。
- **DeskUse** は、ランタイムのインストールが不要なネイティブプログラムで、スクリーンショットに番号マークを描き込み、必要に応じて Windows OCR に切り替えます。クラウド上の AI アプリ向けに、OAuth によるサインイン付きの公開 HTTPS アドレスをパソコンに割り当てることもできます。新しいプロジェクトのためユーザー層はまだなく、クライアントの設定手順はどれもエンドツーエンドで検証されていません。
- どちらも Windows 専用で、あなたのアカウントの権限で動作します。どちらもサンドボックスではありません。

## 項目ごとの比較

| | Windows-MCP | DeskUse | Windows-MCP の出典 |
|---|---|---|---|
| ライセンス | MIT | MIT | README |
| 対応プラットフォーム | Windows 10 と 11 | Windows のみ。Windows 11 で開発、Windows 10 は未検証 | README |
| インストールするもの | Python 3.14 以降と `uv`。`uvx windows-mcp serve` で実行。初回の起動時は依存関係のインストールに 1〜2 分かかることがあると README で注意 | GitHub リリースの `.exe` 1 つ。内蔵トンネルは同梱の 2 つ目の `.exe` を使用 | README「Installation」 |
| トランスポート | stdio、SSE、Streamable HTTP | stdio、Streamable HTTP（SSE ストリームなし） | README「Transport Options」 |
| リモートのサインイン | ベアラーキー、IP 許可リスト、自前の証明書による TLS、事前に設定したクライアントでの OAuth 2.0 + PKCE。動的登録は無効。リダイレクト URI はループバックのみ | 動的クライアント登録、PKCE、パソコンに表示される 6 桁のペアリングコードを使う OAuth 2.1。OAuth スコープによる制限は行わず、トークンは暗号化せずに保存 | README「Security & Access Control」 |
| 公開 HTTPS アドレス | 見つからず（ネットワーク経路は自分で用意） | 同梱の Tailscale Funnel サイドカー（Tailscale アカウントが必要）、または Cloudflare の `cloudflared` で内蔵 | README |
| 画面の読み取り | 要素 ID 付きの UI Automation ツリー（`Snapshot`）、任意のスクリーンショット（`use_vision`）、`Screenshot` ツール、ブラウザー用の DOM モード | 前面または対象ウィンドウの UI Automation 一覧（最大 120 要素）とスクリーンショット。コントロールを名前で直接指定することも可能。ウィンドウのテキスト（`read`） | README「MCP Tools」 |
| スクリーンショット上の番号マーク | 未確認 | あり | README |
| OCR | 見つからず | UI Automation で見つかる要素が少ないときに Windows OCR。インストール済みの言語のみ | README |
| マウスとキーボード | あり | あり。要素のクリックと入力では、まず UI Automation のコントロールパターンを試す。制限はあるが、マウスとキーボードを使わずに、[ユーザーのウィンドウの後ろにあるウィンドウで作業](../guides/work-in-background.md)することもできる | README |
| シェルとファイル | `PowerShell` ツールと `FileSystem` ツール | PowerShell と cmd のセッション。ファイルの読み取り、書き込み、編集、一覧、検索 | README |
| Office 文書 | 見つからず | Excel、Word、PDF、CSV を読み取り、`.xlsx` と `.docx` を新規作成（既存ファイルは編集しない） | README |
| ブラウザー | Chrome、Edge、Firefox 向けの UI Automation 経由の DOM モード。`Scrape` ツール | Chrome DevTools Protocol 経由のタブ、ページ移動、ページのテキスト（デバッグ用ポートを付けて自分で起動した Chrome のみ）。単純な HTTP によるスクレイピング | README |
| その他のツール | Registry、Notification、Process、Clipboard、複数選択と複数編集 | クリップボード、プロセス一覧、ウィンドウ操作 | README |
| ツールの数 | 21 個を掲載。`--tools` または `--exclude-tools` で選択 | 既定では統合ツール（`deskuse`）1 つ、`--full-tools` で 41 個。設定でグループ単位で無効化できる | README「Tool Selection」 |
| 実行前の確認 | AI が新たに操作を始めるたびに、カウントダウン付きの同意ダイアログ：**Allow now** または **Deny**。応答がなければ操作が始まり、`0` でプロンプトを無効化。ゲートポリシー（`relaxed`、`balanced`、`strict`）で、デスクトップの占有が必要なツールを決める | 高リスク操作の承認プロンプト。**既定では無効**。`--strict-approvals` で有効化。60 秒以内に応答がなければ拒否 | README「Desktop control」 |
| 常に拒否するルール | ツールの許可リストと除外リスト。`Scrape` での SSRF チェック | 破壊的なコマンドと保護対象パスの、パターン照合による一覧。ポリシーファイルを編集しても削除できない。サンドボックスではない | README |
| 操作を取り戻す | マウスを動かすか `Ctrl+Alt+Shift+Backspace` でデスクトップがユーザーに戻る。10 秒間入力がないと AI が再び操作を始めることがある（設定可能） | AI の入力操作中に物理的な入力があると、操作は終わる。10 秒間入力がないか（設定可能）、画面上のステータス表示、コンソール、トレイのいずれかで**再開**を押すと、AI が続行する。30 秒以内にもう一度割り込むと、**再開**を押すまで待つ | README「Desktop control」 |
| 停止 | 操作を取り戻すショートカットキー、またはマウスの移動。すでに実行中の PowerShell コマンドやアプリの起動は、取り戻した後も続くことがあると README に注記あり | 緊急停止のショートカットキー <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> とステータス表示のボタン。HTTP モードではコンソールとトレイのボタンも。ほかのプログラムがこのショートカットキーを使っている間は、AI の作業中だけ機能する | README |
| 機密データ | 見つからず | スクリーンショットでパスワードマネージャーのウィンドウを黒塗り。パスワード欄は観測で黒塗りし、UI Automation の応答が間に合えばアクション後のスクリーンショットでも黒塗り。パスワード欄のクリック、呼び出しが対象とするパスワード欄への入力、パスワード欄にキーボードフォーカスがあるときの対象を指定しない入力を拒否。テキスト中の既知の形式のシークレットをマスキング。それ以外の画像の内容は検査しない | README |
| テレメトリ | 匿名の利用状況テレメトリが既定で有効。`ANONYMIZED_TELEMETRY=false` で無効化。README によると、個人情報、ツールの引数、出力は収集しない | ソースコードには、独自のテレメトリ、クラッシュレポート、更新確認は見つからなかった（2026-12-03 に監査）。同梱の Tailscale ヘルパーは、動作しているときは常に Tailscale 自身のクライアントログを Tailscale に送信する。`--stdio` も `--tunnel none` も付けずに起動すると、このヘルパーが起動されることがある | README「Telemetry」 |
| 手順が書かれているクライアント | Claude Desktop（Microsoft Store 版を含む）、Claude Code（WSL を含む）、Codex、Gemini CLI、Perplexity Desktop、Qwen Code、Autohand Code | Claude Code、Claude Desktop と claude.ai、Cursor、VS Code、Codex と ChatGPT デスクトップ、Gemini CLI、Antigravity、Cline、Gemini アプリ。すべてベンダーのドキュメントに基づくもので、エンドツーエンドで検証済みのものはない | README「Installation」 |
| 入手先 | PyPI、MCP Registry、Claude のコネクターディレクトリ | GitHub リリースのみ | README、レジストリ、コネクターページ |
| コード署名 | 対象外（`uv` で実行する Python パッケージ） | `.exe` はコード署名されておらず、SmartScreen が警告を表示 | |
| これまでの実績 | リポジトリの作成は 2025-05、最初の GitHub リリースは 2025-06。リリースは計 21 件で、最新は 2026-12-02 の v0.9.1 | 新しいプロジェクト。最初の GitHub リリースは 2026-12-07 の 2.0.0 | GitHub |

## Windows-MCP が優れている点

- **ユーザーと実績。** 実績があり広く使われている Windows 向け MCP サーバーです。Discord のコミュニティと外部のコントリビューターがいて、2025-06 から GitHub でリリースを重ねています（リポジトリ自体の作成は 2025-05）。クライアントごとの手順は実際の利用を反映しており、Codex や Claude Code の起動タイムアウトへの対処といった回避策も含まれています。DeskUse のほうが多くのクライアントの手順を載せていますが、どれもベンダーのドキュメントから導いたもので未検証であり、ユーザー層もまだありません。
- **配布。** `uvx windows-mcp` でインストールでき、MCP Registry に掲載され、Claude のコネクターディレクトリから追加できます。DeskUse は手動でダウンロードする必要があります。
- **エッジケースへの対処と記録。** README は、Claude Desktop の Microsoft Store 版、WSL 上の Claude Code、ローカライズされたスタートメニューの名前、UI Automation のタイムアウトや応答しなくなるアプリのプロセス単位の除外、IAccessible2 経由の Firefox、ディスプレイと DPI の一覧、XAML のシェル画面でのドラッグの制限まで扱っています。新しいプロジェクトは、こうしたケースの多くにまだ遭遇していません。
- **翻訳。** README は 10 言語で提供されており、ツールの説明と画面上のプロンプトを Windows の表示言語に合わせられます。DeskUse のコンソール、認可ページ、トレイは英語、簡体字中国語、日本語のいずれかで表示され（`--lang` または `config.json` で指定し、指定がなければ Windows の表示言語に従います）、ドキュメントサイトも同じ 3 言語で提供しています。README は 8 言語あります。
- **操作前の同意。** AI が新たに操作を始めるたびにダイアログが表示されます。DeskUse は、既定ではプロンプトを一切表示しません。
- **HTTP の既定設定。** README によると、既定では CORS ヘッダーを送らず、Host ヘッダーを検証します。DeskUse の OAuth のトークンエンドポイントと登録エンドポイントは `Access-Control-Allow-Origin: *` を返します。
- **限界についての率直な説明。** README は、取り戻しの機能は「best-effort, not a security boundary」（ベストエフォートであり、セキュリティ境界ではない）であり、ゲートポリシーが扱うのは「desktop interference, not permissions or data safety」（デスクトップでの干渉であって、権限やデータの安全性ではない）と述べています。

## DeskUse が異なる点

それぞれの項目に、その制限を併記します。

- **ランタイムのインストールが不要。** ネイティブプログラム 1 つで動き、Python、`uv`、Node.js は不要です。内蔵トンネルは同梱の 2 つ目のプログラムを使い、バイナリはコード署名されていません。
- **番号マークと OCR。** スクリーンショットには要素ごとに番号が付き、サーバーはクリックする前にその要素がまだあることを確認します。UI Automation の情報が少ないアプリは OCR で補いますが、対象はお使いの Windows ユーザーにインストールされている言語だけです。
- **クラウド上の AI アプリに対応。** Streamable HTTP、クライアント登録とペアリングコードに対応した OAuth 2.1 サーバー、`*.ts.net` の公開アドレスを得るための同梱の仕組みを備えています。これは Gemini アプリのカスタムアプリに必要なものです。Tailscale アカウントが必要で、Gemini アプリはカスタムアプリを追加できるユーザーを制限しており（[Gemini アプリのページ](../clients/gemini-app.md)を参照）、どのクライアントでもエンドツーエンドの検証はまだ記録されていません。
- **AI のしていることが見える。** 2 つ目のポインター、光る画面の縁、ステータス表示が、AI がデスクトップで何をしているかを示します。シェルとファイルの操作は表示されません。
- **常に拒否するルール。** ディスクのフォーマット、ファイルツールによる `C:\Windows` 以下への書き込みといった操作は、どのモードでも拒否されます。これは文字列パターンの照合でありサンドボックスではありません。また、そのほかの高リスク操作の承認プロンプトは既定で無効です。既定の動作は[セキュリティモデル](../concepts/security-model.md)にまとめています。
- **Office なしで文書を扱う。** Excel、Word、PDF、CSV を読み取り、`.xlsx` と `.docx` を新規作成します。既存の文書は編集しません。
- **既定ではツールは 1 つ。** クライアントに見えるのは `deskuse` ツール 1 つだけなので、ツール一覧が短く保たれます。操作ごとに別々のツールを使いたいクライアントでは `--full-tools` を使えます。

## Windows-MCP を選ぶとよい場合

- 実績が長くコミュニティのサポートもある、広く使われているプロジェクトを使いたい
- PyPI、MCP Registry、Claude のコネクターディレクトリからインストールしたい
- Microsoft Store 版の Claude Desktop、WSL 上の Claude Code、Perplexity Desktop、Qwen Code を使っている（いずれも README に手順がある）
- AI がデスクトップを使い始める前に同意を求めてほしい
- SSE トランスポート、IP 許可リスト、レジストリへのアクセス、Windows のトースト通知が必要
- Python と `uv` をすでに使っている

## DeskUse を選ぶとよい場合

- Python などのランタイムをインストールしたくなく、未署名の実行ファイルを受け入れられる
- スクリーンショット上の番号マークと、UI Automation の情報が少ないアプリ向けの OCR がほしい
- Gemini アプリ（アカウントが条件を満たす場合）や claude.ai などのクラウド上の AI アプリから、トンネルを自分で構築することなく、OAuth とペアリングコードを使って HTTPS でパソコンに接続したい
- 同じサーバーで Excel、Word、PDF ファイルを読み取ったり、`.xlsx` と `.docx` を新規作成したりしたい
- 新しいプロジェクトを試して、うまく動いたことを報告してもよい

どちらを選ぶ場合も、まずは試しても困らないパソコンやアカウントでテストしてください。

## 関連ページ

- [すべての比較](./index.md)
- [内蔵の Computer Use と MCP サーバーの比較](./built-in-computer-use.md)
- [クロスプラットフォームのツールとの比較](./cross-platform-tools.md)
- [Computer Use とは？AI が Windows パソコンを操作するしくみ](../concepts/computer-use.md)
