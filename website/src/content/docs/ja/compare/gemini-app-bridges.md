---
title: "Gemini アプリとローカルのパソコンをつなぐブリッジの比較"
description: "gemini-local-bridge や WebAI2PC は Gemini アプリをパソコンにつなぎ、ファイルとコマンドを扱います。DeskUse は GUI 操作も加えます。"
sidebar:
  label: Gemini アプリ用ブリッジ
  order: 50
---

gemini-local-bridge、WebAI2PC、gemination は、Gemini アプリをローカルのパソコンにつなぎ、ファイルの操作やコマンドの実行をできるようにします。DeskUse も同じことができ、さらに Windows のデスクトップそのもの（画面、マウス、キーボード）を操作できます。ただし Windows 専用で、シークレットの保存はこれらの一部ほど慎重ではありません。

:::note[この比較の確認状況]
**最終確認日：2026-12-03。** 各プロジェクトに関する記述は、同日に読んだ各プロジェクト自身の README と GitHub のリリースページ（下にリンクがあります）に基づきます。3 つとも 2026 年 11 月に作られた新しいプロジェクトで、今も頻繁に変わっています。DeskUse に関する記述はソースコードに基づきます。「見つからず」は README を読んでも記載が見当たらなかったという意味で、機能がないという意味ではありません。
:::

## これらのプロジェクトがしていること

Gemini アプリは、自分の MCP サーバーを HTTPS アドレスで**カスタムアプリ**として呼び出せます。少数のオープンソースプロジェクトがこれを利用して、Gemini からパソコンにアクセスできるようにしています。構成は、ローカルのサーバー、そのサーバーに公開 HTTPS アドレスを与えるトンネル、自分だけが接続できるようにする OAuth のサインインです。違いは、サーバーが Gemini に何を許すかにあります。

- **[gemini-local-bridge](https://github.com/Abinanthan-CG/gemini-local-bridge)**：「A local-first, security-hardened Rust + Tauri v2 desktop & system-tray MCP server that connects the Google Gemini App directly to your Windows PC over Tailscale Funnel」（Tailscale Funnel 経由で Google Gemini アプリを Windows パソコンに直接つなぐ、ローカルファーストでセキュリティを強化した、Rust + Tauri v2 のデスクトップ・システムトレイ MCP サーバー）。ワークスペースフォルダー、ダウンロード、画像のプレビュー、許可リストにあるコマンド、Google Drive との同期のための 16 個のツールがあります。
- **[WebAI2PC](https://github.com/cosmosomo/WebAI2PC)**：「self-hosted remote MCP gateway connecting Gemini and ChatGPT to your local Windows, macOS, or Linux PC」（Gemini と ChatGPT をローカルの Windows、macOS、Linux パソコンにつなぐ、セルフホスト型のリモート MCP ゲートウェイ）。シェル、Python、Office の編集を含む 16 個のワークスペース用ツールと、複数のトンネルの選択肢があります。
- **[gemination](https://github.com/remorser58/gemination)**：韓国語のプロジェクトで、ウェブ版の Gemini を macOS、Windows、Linux のローカルのパソコンにつなぎ、ファイル、検索、Git、シェルコマンド、バックグラウンドプロセスを扱えるようにします。トンネルは独自の UI で選べます。
- **DeskUse**：Windows 向けの Computer Use（AI にパソコンを操作させること）用の MCP サーバーです。ファイル、シェル、文書に加えて、画面を見てアプリケーションを操作します。

## 項目ごとの比較

| | gemini-local-bridge | WebAI2PC | gemination | DeskUse |
|---|---|---|---|---|
| 対応プラットフォーム | Windows 10/11 x64 | Windows 10/11、macOS、Linux | macOS、Windows、Linux | Windows のみ |
| インストール | ソースからビルド（Rust、Visual Studio Build Tools、WebView2）。GitHub リリースなし | リリースの zip。Windows 版の zip には Python 3.12 を同梱。リリース 1 件（v1.2.2） | Bun 1.4 以降を使ってソースから。リリース 1 件（v0.2.0） | GitHub リリースの `.exe` 1 つ。コード署名なし |
| 画面、マウス、キーボード | ツール一覧になし | 見つからず | 見つからず | あり：UI Automation、番号マーク、OCR、クリック、入力、ショートカットキー |
| ファイル | ワークスペースフォルダー内。その外へのアクセスにはユーザーの承認が必要 | 許可したフォルダー内 | ワークスペースのルート内 | アカウントがアクセスできる場所ならどこでも。`allowed_roots` で書き込みを制限できる。一部のシステムパスとサーバー自身のパスは常に拒否 |
| コマンド | 許可リストにあるプログラムのみ（`git`、`node`、`python` など数個）。シェルはなく、Job Object 内で実行 | ウィンドウを表示せずにシェルと Python を実行 | シェルコマンドとバックグラウンドプロセス | Job Object 内の PowerShell と cmd のセッション。破壊的なコマンドの一覧は常に拒否 |
| Office 文書 | ツール一覧になし | `.docx` と `.xlsx` をその場で編集。PDF と PPTX を読み取り | 見つからず | Excel、Word、PDF、CSV を読み取り。`.xlsx` と `.docx` を新規作成 |
| トンネル | Tailscale Funnel（ユーザーが自分でインストールして有効化） | `srv.us` への OpenSSH、Cloudflare（クイックトンネル、Workers、名前付きトンネル）、または自前のサーバー | Tailscale Funnel、Cloudflare Quick Tunnel、自前の HTTPS URL のいずれかを UI で選択 | 同梱の Tailscale Funnel サイドカー（Tailscale アカウントが必要）、すでに動いている Tailscale クライアント、または `cloudflared` |
| サインイン | OAuth 2.1、PKCE、動的登録。ペアリング後は登録と認可がロックされ、要求に応じて 5 分間だけ再び開く | OAuth 2.1、PKCE、RFC 8707 によるオーディエンスの分離。README によると、登録で受け付けるリダイレクト URI は Google Gemini と ChatGPT のドメインのものだけ | OAuth 2.1、PKCE、動的登録、RFC 8707 | OAuth 2.1、PKCE、URL に到達できる人なら誰でも使える動的登録（レート制限あり）。OAuth スコープによる制限は行わない |
| 本人であることの確認 | 6 桁の PIN（Argon2id ハッシュとしてのみ保存）。5 回失敗すると 15 分間ロック | パソコン上の同意コード（README には 4 桁と 6 桁の TOTP の方式が記載されている） | 1 回限りのオーナー承認コード（ハッシュとして保存） | パソコンに表示される 6 桁のペアリングコード。有効期限は 10 分、1 回限り、レート制限あり、失敗が続くとロック時間が延びる |
| ディスク上のシークレット | Windows DPAPI で暗号化 | トークンを SHA-256 ダイジェストとして保存 | 未調査 | トークンとシークレットをデータフォルダーに平文で保存 |
| 承認 | 承認用のタブと、ワークスペース外へのアクセスを承認する PIN 保護付きのモバイルページ | フォルダーごとの L1〜L4 のレベル、セッションごとのフォルダーロック、元に戻すためのスナップショット、ごみ箱フォルダー | 読み取り専用のプリセット。JSONL 形式の監査ログ | 高リスク操作の承認プロンプトは**既定では無効**（`--strict-approvals`） |
| ほかのクライアント | 記載なし | ウェブ版 ChatGPT（Plus と Pro では読み取り専用のツール）、ローカルの stdio クライアント | ローカルの stdio クライアント | ローカルの stdio クライアント。HTTPS 経由の ChatGPT デスクトップと claude.ai（未検証） |
| 出典 | [README](https://github.com/Abinanthan-CG/gemini-local-bridge) | [README](https://github.com/cosmosomo/WebAI2PC)、[リリース](https://github.com/cosmosomo/WebAI2PC/releases) | [README](https://github.com/remorser58/gemination)、[リリース](https://github.com/remorser58/gemination/releases) | ソースコード |

## これらのプロジェクトが優れている点

- **シークレットと登録。** gemini-local-bridge はシークレットを DPAPI で暗号化し、PIN はハッシュとしてのみ保存し、Gemini とのペアリングが済むとクライアント登録をロックします。WebAI2PC はトークンをダイジェストとしてのみ保存します。DeskUse はトークンを平文で保存し、登録を開いたままにしています。ただし制限があり、登録は全体で 1 分あたり 20 件まで、クライアントの表は 256 件までで、新しい登録によって押し出されるのはペアリングを完了していないクライアントだけです。
- **アクセス範囲の制限。** 3 つとも、ファイルへのアクセスをワークスペースフォルダーに限定しています。gemini-local-bridge は、AI がその外に出る前に確認し、許可リストにあるプログラムだけを実行し、シェルはありません。DeskUse は、既定ではあなたのアカウントの全権限で動作します。
- **トンネルの選択肢。** WebAI2PC と gemination は、固定のアドレスに加えて、アカウント不要のトンネル（`srv.us` への OpenSSH、Cloudflare Quick Tunnel）も用意しています。DeskUse の既定には Tailscale アカウントが必要で、Cloudflare のクイックトンネルを使うには `cloudflared` のインストールが必要なうえ、起動するたびにアドレスが変わります。
- **Office の編集。** WebAI2PC は既存の Word・Excel ファイルをその場で編集できます。DeskUse は新しいファイルを作るだけです。
- **対応プラットフォーム。** WebAI2PC と gemination は macOS と Linux でも動作します。
- **ChatGPT。** WebAI2PC は、どのプランで読み取り専用のツールになるかも含めて、ウェブ版 ChatGPT での使い方を記載しています。
- **実際のエンドポイントに対するテスト。** gemini-local-bridge には、公開された Funnel アドレスに対して、OAuth とペアリングを含む 31 項目を確認する検証スクリプトが付属しています。DeskUse のリポジトリには自動テストがありますが、Gemini アプリとのエンドツーエンドの実行は記録されていません。

## DeskUse が異なる点

- **デスクトップを操作する。** 番号マーク付きのスクリーンショット、UI Automation ツリー、オフライン OCR、マウスとキーボードの入力を使うため、Gemini はファイルやコマンドだけでなく Windows アプリケーションも操作できます。このグループのほかのプロジェクトで、README にこの機能を挙げているものはありません。
- **トンネルを同梱。** Tailscale Funnel サイドカーがリリースに含まれているため、Tailscale クライアントをインストールする必要はありません。ただし、Tailscale アカウント、最初の 1 回のサインイン、Funnel の有効化は必要です。
- **常に拒否するルールと緊急停止。** 破壊的なコマンドと保護対象のパスはどのモードでも拒否されます。また、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押すと、サーバーは状態の確認以外のすべての操作を拒否するようになります（ほかのプログラムがこのショートカットキーを使っている間は、AI の作業中だけ）。ルールは文字列パターンであり、サンドボックスではありません。

## どのブリッジにも関わる未解決の問題

- **Gemini アプリのカスタムアプリを使える人。** Google はこの機能を国、年齢、アカウントの種類、言語で制限しています。これはこのページのすべてのプロジェクトに当てはまります。現在の条件は [Gemini アプリのページ](../clients/gemini-app.md)にあります。
- **画像。** gemini-local-bridge の README には、Gemini アプリは「currently strips binary MCP image blocks (passing only text metadata to the model)」（現在、MCP のバイナリの画像ブロックを取り除き、テキストのメタデータだけをモデルに渡す）とあり、小さな JPEG を base64 のテキストとして送ることで回避しています。この点は未確認です。これが事実なら、Gemini には DeskUse の要素一覧と OCR のテキストは届いても、スクリーンショットは届きません。
- **リフレッシュトークン。** gemini-local-bridge はリフレッシュトークンをローテーションしません。README では、検証スクリプトが確認する項目の 1 つに「non-rotating refresh tokens」（ローテーションしないリフレッシュトークン）が挙げられています。DeskUse は、更新のたびに新しいリフレッシュトークンを発行します。これが Gemini アプリのカスタムアプリの接続に影響するかどうかは未検証です。[リモート認証](../concepts/remote-auth.md)をご覧ください。

## どれを選ぶか

次の場合は、ファイルとコマンド向けのブリッジのいずれかを選んでください。

- Gemini に扱わせたいのがファイル、コード、コマンドだけ
- 既定で AI の操作範囲をワークスペースフォルダー内に限定したい
- 暗号化されたシークレット（gemini-local-bridge）や、アカウント不要のトンネル（WebAI2PC、gemination）がほしい
- macOS や Linux を使っている（WebAI2PC、gemination）

次の場合は、DeskUse を選んでください。

- Gemini に Windows アプリケーションを画面越しに操作させる必要がある
- 同じサーバーを、ローカルのコーディングエージェントから stdio でも使いたい
- Windows 専用であること、トークンを平文で保存すること、`--strict-approvals` を付けて起動しない限り高リスクの操作を確認なしで実行することを受け入れられる

## 関連ページ

- [すべての比較](./index.md)
- [Gemini アプリから Windows パソコンを操作する](../clients/gemini-app.md)
- [Tailscale Funnel で公開 HTTPS アドレスを用意する](../guides/remote-access.md)
- [内蔵の Computer Use と MCP サーバーの比較](./built-in-computer-use.md)
