---
title: "DeskUse と Desktop Commander の比較"
description: "Desktop Commander は 3 つの OS でターミナル、ファイル、Office 文書を扱えます。DeskUse は Windows で画面、マウス、キーボードの操作を加えます。"
sidebar:
  label: Desktop Commander との比較
  order: 30
---

Desktop Commander と DeskUse は役割が異なります。Desktop Commander は Windows、macOS、Linux で AI クライアントにターミナル、ファイル編集、Office 文書の機能を提供します。一方 DeskUse は、Desktop Commander の一覧にない機能、つまり画面を見てマウスとキーボードを使う機能を、Windows でのみ提供します。

:::note[この比較の確認状況]
**最終確認日：2026-12-03。** Desktop Commander に関する記述は、同日に読んだ [README](https://github.com/wonderwhy-er/DesktopCommanderMCP)、[リリース](https://github.com/wonderwhy-er/DesktopCommanderMCP/releases)、[MCP Registry](https://registry.modelcontextprotocol.io/v0.1/servers?search=desktop-commander) に基づきます。DeskUse に関する記述はソースコードに基づきます。「見つからず」は README を読んでも記載が見当たらなかったという意味で、機能がないという意味ではありません。
:::

## 役割の違い

Desktop Commander は、自身を「Search, update, manage files and run terminal commands with AI」（AI でファイルを検索・更新・管理し、ターミナルコマンドを実行する）ための手段と説明しています。ツールは、ターミナルセッション、プロセスの管理、ファイルの読み書き、検索、編集で、編集には Excel、Word、PDF ファイルも含まれます。

DeskUse は Computer Use（AI にパソコンを操作させること）のためのサーバーです。主な役割は、Windows の画面を見て、UI Automation、マウス、キーボードでアプリケーションを操作することです。シェル、ファイル、文書のツールもありますが、Desktop Commander のものより機能は単純です。

AI クライアントにコマンドの実行とファイルの変更だけをさせたいなら、Computer Use はまったく必要ありません。

## 項目ごとの比較

| | Desktop Commander | DeskUse | Desktop Commander の出典 |
|---|---|---|---|
| 対応プラットフォーム | Windows、macOS、Linux | Windows のみ | README「How to install」 |
| インストールするもの | Node.js（`npx @wonderwhy-er/desktop-commander@latest`）、またはインストーラースクリプト、Smithery、Docker | `.exe` 1 つ。内蔵トンネルは同梱の 2 つ目の `.exe` を使用 | README |
| 画面を見る、マウスとキーボード | 見つからず | あり：UI Automation の一覧、番号マーク付きスクリーンショット、Windows OCR への切り替え、クリック、入力、ショートカットキー、スクロール、ドラッグ | README のツール表 |
| ターミナル | 長時間実行のプロセス、対話型セッション、出力のページング、プロセスの一覧と終了 | 出力をページングする PowerShell と cmd のセッション。プロセス一覧 | README のツール表 |
| メモリ上でのコード実行 | Python、Node.js、R をファイルに保存せずに実行 | 提供なし | README「Features」 |
| ファイル | 読み取り、書き込み、移動、一覧、ripgrep による検索、対象を絞ったテキスト置換 | 読み取り、書き込み、対象を絞った編集、一覧、検索 | README のツール表 |
| Excel | `.xlsx`、`.xls`、`.xlsm` の読み取り・書き込み・編集・検索 | 読み取り。`.xlsx` の新規作成 | README「Features」 |
| Word | `.docx` の読み取り・作成・編集・検索 | 読み取り。`.docx` の新規作成 | README「Features」 |
| PDF | 読み取り。Markdown からの作成。既存の PDF の変更 | テキストの抽出のみ | README「Features」 |
| リモート利用 | ホスト型サービス `mcp.desktopcommander.app` を通じた「Remote MCP」：パソコンで「Remote Device」プロセスを動かし、ChatGPT、Claude web などの AI サービスをホスト型のエンドポイントに接続する。README によると、このサービスは呼び出しを中継するために、ツールの引数と結果を短期間保存する | パソコンから Streamable HTTP を提供し、独自の OAuth 2.1 サーバーとペアリングコードを持つ。通信はトンネルプロバイダー（同梱の Tailscale Funnel サイドカー、または `cloudflared`）が運び、サインインとツールの呼び出しはパソコン上で処理される | README「ChatGPT / Claude Web (Remote MCP)」「Remote calls and server-side retention」 |
| 実行内容の制限 | コマンドのブロックリストと `allowedDirectories`。README によると、どちらも「can be bypassed」（回避できる）うえ、ディレクトリの制限はターミナルコマンドには適用されない | 常に拒否される、パターン照合による破壊的なコマンドの一覧。`allowed_roots` が制限するのはファイルの書き込みのみ。高リスク操作の承認プロンプトは**既定では無効** | README「Configuration Management」 |
| 分離 | Docker でのインストールが可能 | コンテナで動かす選択肢はなし。分離モードは限定的なので、VM か別の Windows アカウントを使う | README「Docker Support」 |
| ログ | ツール呼び出しの履歴と引数のログをローカルのディスクに保存 | 300 件分のアクションログをメモリ上に保持。ディスクに残るのは、引数を含まない HTTP リクエストのログ（`logs\mcp-http.log`）だけ | README「Local Tool History and Audit Logs」 |
| テレメトリ | 仮名化されたテレメトリ。`telemetryEnabled: false` で無効化。README によると、ファイルの内容、パス、コマンドの引数は収集しない | ソースコードには、独自のテレメトリ、クラッシュレポート、更新確認は見つからなかった（2026-12-03 に監査）。同梱の Tailscale ヘルパーは、動作しているときは常に Tailscale 自身のクライアントログを Tailscale に送信する。`--stdio` も `--tunnel none` も付けずに起動すると、このヘルパーが起動されることがある | README「Data Collection & Privacy」 |
| 手順が書かれているクライアント | Claude Desktop、Claude Code、Cursor、Windsurf、VS Code、Cline、Roo Code、Trae、Kiro、Codex、JetBrains、Gemini CLI、Augment Code、Qwen Code、ChatGPT と Claude web | Claude Code、Claude Desktop と claude.ai、Cursor、VS Code、Codex と ChatGPT デスクトップ、Gemini CLI、Antigravity、Cline、Gemini アプリ。エンドツーエンドで検証済みのものはない | README |
| 入手先 | npm、Smithery、Docker Hub、MCP Registry | GitHub リリースのみ。`.exe` はコード署名されていない | README、レジストリ |
| これまでの実績 | リポジトリは 2024-12 から。GitHub リリース 46 件、最新は 2026-11-18 の v0.3.4 | 新しいプロジェクト。最初の GitHub リリースは 2026-12-07 の 2.0.0 | GitHub |

## Desktop Commander が優れている点

- **3 つのプラットフォーム。** Windows に加えて macOS と Linux でも動作します。DeskUse は Windows でしか動作しません。
- **Office 文書。** 既存の Excel・Word ファイルを編集し、PDF を変更できます。DeskUse は、これらを読み取ることと、簡単な `.xlsx` と `.docx` を新規作成することしかできません。
- **ターミナルとコードの作業。** 対話型のプロセス、メモリ上でのコード実行、ripgrep による検索、検索と置換による編集が中心的な機能です。
- **自前のトンネルなしでリモート利用。** ホスト型の Remote MCP を使えば、Tailscale や Cloudflare を自分で動かさなくても、ChatGPT や Claude web からパソコンに接続できます。その代わり、経路に第三者のサービスが入ります。DeskUse は OAuth サーバーをパソコン上に置きますが、トンネル用のアカウントが必要です。
- **コンテナで動かす選択肢。** Docker でインストールするとコンテナ内で動作し、README ではこれをホストシステムからの分離と説明しています。DeskUse のシェルとファイルのツールは、常にホスト上で動作します。
- **成熟度と普及。** 2024 年から使われており、手順が書かれたクライアントが多く、複数のディレクトリに掲載されています。

## DeskUse が異なる点

- **GUI を操作する。** 番号マーク付きのスクリーンショット、UI Automation ツリー、オフライン OCR、マウスとキーボードの入力を使います。インストーラー、設定ダイアログ、コマンドラインのないデスクトップアプリに使えます。UI Automation が読み取るのは前面または対象のウィンドウだけで、OCR が認識するのはインストール済みの言語だけです。
- **ランタイム不要のネイティブプログラム。** Node.js は不要です。バイナリは未署名で、初回の実行時に SmartScreen が警告を表示します。
- **自分のパソコン上のリモートエンドポイント。** OAuth 2.1、クライアント登録、ペアリングコードがサーバーの内部で動作します。OAuth スコープによる制限は行わず、トークンは暗号化されずにディスクに保存され、クラウド上のクライアントでのエンドツーエンドの検証はまだ記録されていません。
- **常に拒否するルール。** 一部の破壊的なコマンドと保護対象のパスは、どのモードでも拒否されます。Desktop Commander のブロックリストと同様、これは文字列のチェックであり、モデルが本気で回避しようとすれば回避できる可能性があります。サンドボックスではありません。

## 両方を併用する

同じ AI クライアントで両方を並べて使うこともできます。ターミナル、ファイル、文書は Desktop Commander、画面は DeskUse という分担です。その場合は、仕事ごとに使うべきツールがモデルにとって 1 つに定まるように、DeskUse 側のシェル、ファイル、文書のツールを無効にすることを検討してください。設定のスイッチは `system_tools.enable_shell`、`enable_filesystem`、`enable_documents` です（[設定リファレンス](../reference/config.md)を参照）。各サーバーは自分のツールにだけ自分のルールを適用し、相手の動作は見えません。

## Desktop Commander を選ぶとよい場合

- macOS や Linux、または複数のプラットフォームで作業する
- 作業の中心がコマンド、コード、ファイルで、アプリケーションをクリックして操作することではない
- 既存の Excel、Word、PDF ファイルを編集する必要がある
- ホスト型のリモート接続や Docker コンテナを使いたい

## DeskUse を選ぶとよい場合

- AI に Windows アプリケーションを GUI で操作させる必要がある
- UI Automation、番号マーク、OCR による画面の読み取りがほしい
- ホスト型のリレーを経由せず、自分のパソコンから提供するリモートエンドポイントを使いたい
- 新しい、Windows 専用のプロジェクトであることを受け入れられる

## 関連ページ

- [すべての比較](./index.md)
- [DeskUse と Windows-MCP の比較](./windows-mcp.md)
- [Excel・Word・PDF・CSV ファイルを扱う](../guides/office-documents.md)
- [Computer Use とは？AI が Windows パソコンを操作するしくみ](../concepts/computer-use.md)
