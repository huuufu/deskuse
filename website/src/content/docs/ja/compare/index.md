---
title: "Windows 向け MCP サーバー・Computer Use ツールの比較"
description: "Windows 向け MCP サーバーの比較表（確認日付き）。DeskUse を Windows-MCP などのツールや、AI アプリ内蔵の Computer Use と比べます。"
sidebar:
  label: 概要
  order: 0
---

Windows で Computer Use（AI にパソコンを操作させること）を実現するオープンソースの MCP サーバーとしては、Windows-MCP がすでに実績を積んでいます。clawdcursor、agent-desktop、Cua Driver は macOS と Linux にも対応しており、Claude Desktop と ChatGPT デスクトップアプリには Computer Use が内蔵されています。DeskUse は Windows 専用の新しい選択肢で、HTTPS で接続するクラウド上のアプリも含め、複数の AI クライアントを 1 つのネイティブプログラムで扱いたい人に向けたものです。

## このページの読み方

- **最終確認日：2026-12-03。** ほかのプロジェクトに関する記述はすべて、その日に読んだ各プロジェクト自身の README またはベンダーのページに基づいており、出典は表の下にリンクしています。プロジェクトの変化は速いため、リンク先のページの記載を正としてください。
- **DeskUse の列**は、その制限も含めてソースコードに基づいています。
- 「**見つからず**」は、そのプロジェクトの README を読んでも該当する機能の記載が見当たらなかったという意味です。機能がないという意味ではありません。
- 「**未確認**」は、私たちには判断できなかったという意味です。
- メンテナーの方からの訂正は Issue で歓迎します。表と日付を更新します。

## Windows 向けオープンソース Computer Use MCP サーバー

| | DeskUse | [Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | [clawdcursor](https://github.com/AmrDab/clawdcursor) | [Desktop Commander](https://github.com/wonderwhy-er/DesktopCommanderMCP) | [agent-desktop](https://github.com/vercel-labs/agent-desktop) |
|---|---|---|---|---|---|
| 対応プラットフォーム | Windows のみ | Windows 10 と 11 | Windows、macOS、Linux | Windows、macOS、Linux | macOS、Windows、Linux |
| 必要なランタイム | なし：ネイティブの `.exe`。内蔵トンネルは同梱の 2 つ目の `.exe` を使用 | Python 3.14 以降と `uv` | Node.js 20 以降、または Claude Desktop 用の `.mcpb` 拡張機能 | Node.js、または Docker | ネイティブバイナリを含む npm パッケージ、またはリリースのネイティブアーカイブ |
| マウスとキーボード | あり | あり | あり | 見つからず | あり |
| UI Automation（アクセシビリティ）ツリーの読み取り | あり。前面または対象ウィンドウ、最大 120 要素。要素の名前を指定した操作も可能 | あり | あり | 見つからず | あり |
| スクリーンショット上の番号マーク | あり | 未確認 | 見つからず（要素名で操作） | 見つからず | 見つからず（JSON 内の要素参照で操作） |
| オフライン OCR | あり。Windows OCR、インストール済みの言語のみ | 見つからず | あり | 見つからず | 見つからず |
| シェル | あり | `PowerShell` ツール | ツール一覧になし | あり | コマンド一覧になし |
| ファイル | 読み取り、書き込み、編集、一覧、検索 | `FileSystem` ツール | ツール一覧になし | あり | コマンド一覧になし |
| Office なしで Excel / Word / PDF | 3 種類とも読み取り可。`.xlsx` と `.docx` を新規作成。既存ファイルの編集は不可 | 見つからず | 見つからず | Excel と Word の読み取り・書き込み・編集。PDF の読み取り・作成・変更 | 見つからず |
| サインイン済みのブラウザー | CDP 経由でタブ、ページ移動、ページのテキスト。対象はデバッグ用ポートを付けて自分で起動した Chrome | UI Automation 経由の DOM モード | Playwright 経由で専用の Chrome または Edge プロファイル。普段のブラウザーはアクセシビリティツリー経由 | 見つからず | 未確認 |
| リモート用のトランスポート | Streamable HTTP | stdio、SSE、Streamable HTTP | `127.0.0.1` 上の HTTP（ベアラートークン付き） | ホスト型の Remote MCP サービス経由 | stdio |
| リモートクライアント向けの OAuth | OAuth 2.1、クライアント登録、PKCE、ペアリングコード。スコープによる制限は行わない | OAuth 2.0 + PKCE。登録は無効で、クライアントは事前に設定 | 見つからず | ホスト型サービス経由 | 見つからず |
| 公開 HTTPS アドレスの内蔵 | あり。同梱の Tailscale Funnel サイドカーを使用。Tailscale アカウントが必要 | 見つからず | 見つからず | ホスト型リレー | 見つからず |
| 高リスク操作の前の確認 | **既定では無効**。`--strict-approvals` で、一覧に挙げた高リスク操作のプロンプトを有効化（HTTP モードのみ） | AI が操作を始めるたびに同意のカウントダウン。応答がなければ操作が始まる | ポリシーエンジンなし。同意は最初の 1 回のみ。送信・削除・支払い・閉じる操作の前に確認する、任意で有効にできる確認モード | 見つからず | 見つからず |
| 常に拒否するルール | 破壊的なコマンドと保護対象パスの、パターン照合による一覧。サンドボックスではない | ツールの許可リストと除外リスト | マシンのロックやセッションの終了につながる一部のキー。AI アシスタントのウィンドウには入力しない | コマンドのブロックリストと許可ディレクトリ。README には、どちらも回避できるとある | 見つからず |
| 停止の操作 | 緊急停止のショートカットキー。ユーザーが操作している間は、画面上のステータス表示のボタン。HTTP モードではコンソールとトレイのボタン | 操作を取り戻すショートカットキー、またはマウスの移動 | 画面上のピル型の表示にある停止ボタンと一時停止。`clawdcursor stop` | 見つからず | 見つからず |
| ユーザーがマウスやキーボードを使ったとき | AI の入力操作を終わらせる。10 秒間入力がないか（設定可能）、**再開**を押すと、AI が続行 | デスクトップがユーザーに戻る。10 秒間操作がないと、AI が再び操作を始めることがある | Windows と macOS では、1 秒間操作がなくなるまで待ってから続行 | 対象外（GUI 操作の機能が見つからず） | 見つからず。既定では物理的な入力を使わずに操作 |
| 機密データ | パスワードマネージャーのウィンドウを黒塗り。パスワード欄は観測で黒塗りし、UI Automation の応答が間に合えばアクション後のスクリーンショットでも黒塗り。テキスト中の既知の形式のシークレットをマスキング。画像の内容は検査しない | 見つからず | パスワード欄の値は返さない | 見つからず | 出力に個人的なデスクトップの内容が含まれうると README で警告 |
| テレメトリ | ソースコードには独自のものは見つからなかった（2026-12-03）。同梱の Tailscale ヘルパーは、動作しているときは常に Tailscale のクライアントログを送信する | 匿名の利用データ。既定で有効、オプトアウト方式 | 匿名のエラーレポート。既定で有効、オプトアウト方式 | 仮名化、オプトアウト方式 | 見つからず |
| Windows バイナリのコード署名 | **なし** | 対象外（Python パッケージ） | 対象外（npm パッケージ） | 対象外（npm パッケージ） | 未確認 |
| MCP Registry への掲載 | なし | あり | あり | あり | 検索では見つからず |
| これまでの実績 | 新しいプロジェクトで、リリース履歴なし | 2025-06 以降 21 リリース。Claude のコネクターディレクトリに掲載 | 2026-04 以降 57 リリース | 2025-03 以降 46 リリース | 52 リリース。Vercel Labs の製品 |

出典（すべて 2026-12-03 に閲覧）：リンク先リポジトリにある各プロジェクトの README とリリースページ、[MCP Registry](https://registry.modelcontextprotocol.io/) の検索 API、[Windows-MCP のコネクターページ](https://claude.com/connectors/windows-mcp)。DeskUse：バージョン 2.2.0 のソースコード。

## AI アプリに内蔵された Computer Use

| | Claude Desktop | ChatGPT デスクトップアプリ（Codex） | Gemini アプリ |
|---|---|---|---|
| Windows | 対応 | 対応。ただし前面でのみ動作 | 非対応。Mac のみ |
| 利用できる人 | Pro、Max、Ultra。Team と Enterprise はベータ | ChatGPT Work と Codex（対応地域のみ） | 米国、18 歳以上、個人アカウント、Google AI Plus・Pro・Ultra |
| 権限の扱い | アプリケーションごとに確認。アプリのブロックリスト | アプリごとに確認。「Always allow」の選択肢あり | 使えるアプリを自分で選ぶ |
| 出典 | [Anthropic のヘルプ](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer) | [OpenAI のドキュメント](https://learn.chatgpt.com/docs/computer-use) | [Gemini のリリースノート](https://gemini.google/release-notes/) |

これらは、それぞれのアプリの中でしか使えません。詳しくは[内蔵の Computer Use と MCP サーバーの比較](./built-in-computer-use.md)をご覧ください。

## ほかのツールが優れている点

- **Windows-MCP** は、実績があり広く使われている Windows 向けサーバーです。ユーザー層がはるかに大きく、Claude のコネクターディレクトリに掲載され、PyPI と MCP Registry でパッケージが公開されています。README は 10 言語で提供され、同意ダイアログと SSE トランスポートを備え、多くのエッジケースに対処して文書化しています。
- **clawdcursor、Desktop Commander、agent-desktop、Cua Driver** は macOS と Linux でも動作します。DeskUse は Windows でしか動作しません。
- **Desktop Commander** は、既存の Excel・Word ファイルの編集や PDF の変更ができ、ホスト型のリモート接続と Docker コンテナも提供しており、2024 年から使われています。DeskUse は、簡単な文書を新規作成するだけです。
- **clawdcursor** は、ユーザーがパソコンを使っている間は待機して自分で再開し、任意で有効にできる確認モードを備えています。また、ポリシーゲートを削除した理由を「a click by coordinates went around it.」（座標によるクリックがそれをすり抜けた）と率直に説明しています。DeskUse の拒否ルールも文字列パターンの照合であり、同じ種類の限界があります。
- **agent-desktop** は、既定ではポインターを動かさずにアクセシビリティツリーを通じて操作します。Vercel Labs が手がけており、着実にリリースを重ねています。
- **AI アプリ内蔵の Computer Use**（Claude Desktop と ChatGPT デスクトップアプリ）は、ベンダー自身が提供する機能で、セットアップが不要で、アプリケーションごとに確認し、ベンダーのサポートを受けられます。
- **配布方法。** 表にあるどのプロジェクトも、パッケージマネージャー、レジストリ、ディレクトリのいずれかからインストールできます。DeskUse は、未署名のバイナリを手動でダウンロードする必要があります。

## 目的別の選び方

- **実績があり広く使われている Windows 向け MCP サーバーを使いたい**：[Windows-MCP](./windows-mcp.md)
- **macOS や Linux が必要**：[agent-desktop、Cua Driver、clawdcursor](./cross-platform-tools.md)
- **ターミナル、ファイル、Office 文書だけで足りる**：[Desktop Commander](./desktop-commander.md)
- **Claude Desktop か ChatGPT デスクトップアプリしか使わない**：まずはそのアプリの[内蔵の Computer Use](./built-in-computer-use.md) を試してください。
- **Gemini アプリからパソコンのファイルとコマンドだけを扱えればよい**：[Gemini アプリ用ブリッジの比較](./gemini-app-bridges.md)をご覧ください。
- **番号マーク、OCR、文書ツール、クラウド上のアプリ向けの HTTPS エンドポイントを備え、複数の AI クライアントで使える Windows ネイティブのプログラムが 1 つほしい**：DeskUse。まず[セキュリティモデル](../concepts/security-model.md)を読んでください。承認プロンプトは既定で無効で、バイナリは未署名です。サーバーの OAuth 2.1・`/mcp`・デスクトップ操作のエンドツーエンド動作は 2026-12-07 に Windows 11 上でローカル検証済みですが、サードパーティ製クラウドクライアントでの実機検証はまだありません。

## 詳しい比較

- [DeskUse と Windows-MCP の比較](./windows-mcp.md)
- [Claude・Codex・Gemini 内蔵の Computer Use と MCP サーバーの比較](./built-in-computer-use.md)
- [DeskUse と Desktop Commander の比較](./desktop-commander.md)
- [DeskUse と agent-desktop・cua・clawdcursor の比較](./cross-platform-tools.md)
- [Gemini アプリとローカルのパソコンをつなぐブリッジの比較](./gemini-app-bridges.md)
- [Computer Use とは？AI が Windows パソコンを操作するしくみ](../concepts/computer-use.md)
