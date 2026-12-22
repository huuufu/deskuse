---
title: "DeskUse と agent-desktop・cua・clawdcursor の比較"
description: "クロスプラットフォームの Computer Use ツールと、Windows 専用の MCP サーバーを比較します。アプローチ、対応プラットフォーム、トランスポート、安全設計の違いをまとめています。"
sidebar:
  label: クロスプラットフォームのツールとの比較
  order: 40
---

agent-desktop、Cua Driver、clawdcursor は、Windows、macOS、Linux で AI エージェントに Computer Use（AI にパソコンを操作させること）を提供します。DeskUse は Windows でしか動作しないため、複数の OS が必要なら、これらのいずれかを選んでください。

:::note[この比較の確認状況]
**最終確認日：2026-12-03。** 各プロジェクトに関する記述は、同日に読んだ各プロジェクト自身の README（下にリンクがあります）と GitHub のリリースページに基づきます。DeskUse に関する記述はソースコードに基づきます。「見つからず」は README を読んでも記載が見当たらなかったという意味で、機能がないという意味ではありません。「未確認」は、私たちには判断できなかったという意味です。
:::

## 各プロジェクトの自己紹介

**[agent-desktop](https://github.com/vercel-labs/agent-desktop)**（Vercel Labs、Apache-2.0）。「Computer use for AI agents: see and operate desktop apps on macOS, Windows, and Linux through the OS accessibility tree.」（AI エージェントのための Computer Use：OS のアクセシビリティツリーを通じて、macOS、Windows、Linux のデスクトップアプリを見て操作する）。アクセシビリティツリーを要素ごとの参照付きの JSON として返し、エージェントはその参照を指定して操作します。CLI と C ライブラリとして提供されており、`agent-desktop mcp` でそのコマンドを stdio 上の MCP ツールとして提供します。Windows では UI Automation を使い、Windows 10 1809 以降が必要です。

**[Cua Driver](https://github.com/trycua/cua)**（Cua AI, Inc.、MIT）。cua リポジトリの一部です。このリポジトリの README は現在、ソースアベイラブルのライセンスで提供される別のデスクトップアプリ Cua Spaces を冒頭で紹介しています。Cua Driver は「Background computer-use driver for any agents. Speaks MCP over stdio」（あらゆるエージェント向けのバックグラウンド Computer Use ドライバー。stdio で MCP 通信を行う）と説明されています。CLI、MCP、SDK を提供し、Windows では PowerShell スクリプトでインストールでき、「when the app and platform support it」（アプリとプラットフォームが対応していれば）ポインターを動かさず、フォーカスも奪わずに動作できるとしています。このページで比較するのは Cua Driver だけです。

**[clawdcursor](https://github.com/AmrDab/clawdcursor)**（MIT）。「free, open-source (MIT) MCP server」（無料のオープンソース（MIT）MCP サーバー）で、あらゆる MCP クライアントに、実際の Windows、macOS、Linux のコンピューターを使うための 6 つのツールを提供します。まずアクセシビリティツリーを読み、次に OCR、最後にスクリーンショットを使い、操作のたびに変化が確認できたかどうかを報告します。

## 項目ごとの比較

| | agent-desktop | Cua Driver | clawdcursor | DeskUse |
|---|---|---|---|---|
| 対応プラットフォーム | macOS 13 以降、Windows 10 1809 以降、Ubuntu 24.04 以降 | macOS、Windows、Linux | Windows 10/11、macOS 12 以降、Linux（X11 と Wayland） | Windows のみ |
| インストール | `npm install -g agent-desktop`（ネイティブバイナリを含む）またはリリースのネイティブアーカイブ。macOS と Linux では Homebrew | Windows では `irm https://cua.ai/driver/install.ps1 \| iex` | Claude Code プラグイン、Claude Desktop 用の `.mcpb`、または `npm i -g clawdcursor`（Node.js 20 以降） | GitHub リリースの `.exe` 1 つ。トンネルは同梱の 2 つ目の `.exe` を使用 |
| MCP トランスポート | stdio | stdio | stdio。`127.0.0.1` 上の HTTP（ベアラートークン付き） | stdio。リモートクライアント向けに OAuth 付きの Streamable HTTP |
| 画面の読み取り方 | 要素参照付きのアクセシビリティツリー。「without screenshots or pixel matching」（スクリーンショットや画素の照合を使わない）。`screenshot` コマンドもある | ツリーとスクリーンショットを含むウィンドウの状態。画像を受け付けないモデル向けの `--text-only` モード | アクセシビリティツリー、次に OCR、最後にスクリーンショット。ブラウザーのページは、Playwright で制御する独自のブラウザー経由 | 前面または対象ウィンドウの UI Automation 一覧、番号マーク付きスクリーンショット |
| OCR | 見つからず | 任意の画面認識拡張（別ライセンス。AGPL-3.0 のコンポーネントを含む） | Windows では `Windows.Media.Ocr`、Apple Vision、Tesseract | `Windows.Media.Ocr`。インストール済みの言語のみ |
| ポインターを動かさない操作 | 既定であり（「headless」）。`--headed` で物理的な入力を許可 | アプリとプラットフォームが対応している場合 | アクセシビリティツリー経由で名前を指定。Windows ではウィンドウメッセージ | 要素のクリックと入力では、まず UI Automation のコントロールパターン。それ以外は実際の入力（[バックグラウンド](../guides/work-in-background.md)の場合を除く） |
| シェルとファイル | コマンド一覧に見つからず | Cua Driver については未確認 | ツール一覧になし | シェルセッション、ファイルツール、Excel / Word / PDF / CSV の読み取り |
| サインイン済みのブラウザー | 未確認 | サインイン済みの既存の Chromium プロファイルに接続するには、明示的な `--grant existing-profile` が必要 | Playwright 経由で独自のブラウザープロファイル。普段のブラウザーはアクセシビリティツリー経由で読み取る | CDP 経由のタブ、ページ移動、ページのテキスト。デバッグ用ポートを付けて自分で起動した Chrome のみ |
| 実行前の確認 | 見つからず | 権限モード：`standard`（確認なし、既定）、`bounded`（レビュー済みのマニフェストにあるツールのみ）、`unrestricted` | ポリシーエンジンなし。同意は最初の 1 回のみ。送信・削除・支払い・閉じる操作の前に待機する、任意の確認モード（`CLAWD_CONFIRM=1`） | 承認プロンプトは**既定では無効**。`--strict-approvals` で、一覧に挙げた高リスク操作について有効化 |
| 常に拒否するルール | 見つからず | 未確認 | マシンのロックやセッションの終了につながるキーの短い一覧。AI アシスタントのウィンドウには入力しない。パスワードの値は読み取らない | 破壊的なコマンドと保護対象パスの、パターン照合による一覧。機密ウィンドウを黒塗り。パスワード欄は観測で黒塗りし、UI Automation の応答が間に合えばアクション後も黒塗り。サンドボックスではない |
| 停止とユーザー操作優先 | 見つからず | 未確認 | 画面上のピル型の表示にある停止ボタンと一時停止。1 秒間操作がなくなるまで待ってから自分で続行 | 緊急停止のショートカットキー。ユーザーが操作している間は、再開と停止のボタンが付いた画面上のステータス表示。コンソールとトレイ（HTTP モード）。ユーザーの入力で操作を中断し、10 秒間入力がなければ自動的に続行 |
| クラウド上の AI アプリからのリモートアクセス | 見つからず | Cua Driver では見つからず（cua SDK の `cua host setup` を使うと、自分のコンピューターに cua.ai のリレー経由で接続できるようになる。README では、クラウド上の AI アプリ向けの用途としては説明されていない） | クラウド上のアプリ向けの記載なし。HTTP サーバーは `127.0.0.1` で待ち受け、別のマシンから接続するには SSH トンネルを使うよう README で提案 | あり。同梱の Tailscale Funnel サイドカーまたは `cloudflared` を使用。クラウド上のクライアントでは今のところ未検証 |
| GitHub リリース | 52 件。最新は 2026-12-01 の v1.4.0 | cua リポジトリから、ほかのパッケージと一緒にリリース | 57 件。最新は 2026-11-20 の v2.3.0 | 新しいプロジェクト。初回リリースは 2026-12-07 |

出典：[agent-desktop の README](https://github.com/vercel-labs/agent-desktop)、[cua の README](https://github.com/trycua/cua) と [Cua Driver の README](https://github.com/trycua/cua/tree/main/libs/cua-driver)、[clawdcursor の README](https://github.com/AmrDab/clawdcursor)、各プロジェクトのリリースページ。すべて 2026-12-03 に閲覧。

## これらのツールが優れている点

- **対応プラットフォーム。** 3 つとも Windows に加えて macOS と Linux でも動作します。DeskUse は Windows でしか動作しません。画面の読み取り、入力、ポリシーが Windows の API の上に作られているためです。
- **後ろ盾とリリースのペース。** agent-desktop は Vercel Labs の製品で、cua はドキュメントサイトとベンチマークを持つ企業が開発しています。agent-desktop と clawdcursor は、それぞれ 50 件を超える GitHub リリースを出しています。DeskUse は新しいプロジェクトで、初回リリースは 2026-12-07 です。
- **ユーザーと並行して作業する。** agent-desktop は、既定ではポインターを動かさずにアクセシビリティツリーを通じて操作します。clawdcursor は、ユーザーがパソコンを使っている間は待機し、自分で再開します。DeskUse は、既定では操作するウィンドウを前面に出し、実際の入力に切り替えるときはマウスとキーボードをユーザーと共有します。ユーザーが割り込んだ後は、10 秒間待ちます。呼び出しか設定で指定すると、[バックグラウンドで作業](../guides/work-in-background.md)します。
- **安全上の限界についての記述。** clawdcursor の README は、強制していることとしていないことを分けて説明し、2.0 でポリシーゲートを削除した理由を「a click by coordinates went around it.」（座標によるクリックがそれをすり抜けた）と書いています。同じ種類の限界は DeskUse の拒否ルールにも当てはまります。拒否ルールは文字列パターンの照合であり、サンドボックスではありません。
- **配布。** npm、Homebrew、Claude Code プラグイン、`.mcpb` 拡張機能があるため、インストールや更新がしやすくなっています。clawdcursor は MCP Registry にも掲載されています。

## DeskUse が異なる点

- **OAuth 付きのリモートエンドポイント。** 3 つのいずれの README にも、Gemini アプリのようなクラウド上の AI アプリが HTTPS で接続する方法は記載されていません。DeskUse には、ペアリングコード付きの OAuth 2.1 サーバーと同梱のトンネルがあります。OAuth スコープによる制限は行わず、トークンは暗号化されずに保存され、トンネルには Tailscale アカウントが必要で、クラウド上のクライアントでのエンドツーエンドの検証はまだ済んでいません。
- **ポリシーファイル。** どの操作を高リスクとみなすか、どのアプリの起動を許可するか、どのパスを保護するかは、編集できる YAML ファイルに書かれています。承認プロンプトは既定で無効なので、このファイルが主に決めるのは、常に拒否される操作です。
- **スクリーンショット上の番号マーク。** モデルは番号で要素を指定でき、サーバーは操作の前に、それがまだ同じ要素であることを確認します。
- **シェル、ファイル、文書を同じサーバーで。** Excel、Word、PDF、CSV の読み取りと、`.xlsx` と `.docx` の新規作成ができます。既存の文書は編集しません。
- **ランタイムのインストールが不要。** Windows ネイティブのプログラムですが、コード署名はされていません。

## 今も検索されているアーカイブ済みのプロジェクト

次のプロジェクトは、2026-12-03 時点で GitHub 上でアーカイブされています（読み取り専用で、今後の更新はありません）。代替候補としてではなく、現在の状態を知ってもらうために載せています。

| プロジェクト | どのようなものだったか | 状態 |
|---|---|---|
| [UI-TARS-desktop](https://github.com/bytedance/UI-TARS-desktop) | ByteDance のマルチモーダルエージェント群（Agent TARS と UI-TARS-desktop） | GitHub でアーカイブ済み |
| [bytebot](https://github.com/bytebot-ai/bytebot) | コンテナ化された Linux デスクトップで動作する、セルフホスト型のデスクトップエージェント | GitHub でアーカイブ済み |
| [MCPControl](https://github.com/claude-did-this/MCPControl) | Windows を自動操作するための MCP サーバー | アーカイブ済み。README によると 2026 年 11 月にアーカイブされ、今後はメンテナンスされない |

## クロスプラットフォームのツールを選ぶとよい場合

- macOS や Linux が今、または今後必要になる
- 実際のポインターをほとんど、またはまったく使わず、アクセシビリティ上の名前で操作したい（agent-desktop、clawdcursor）
- リリースの実績があり、チームや企業が支えているツールを使いたい
- AI クライアントが同じコンピューターで動いていて、stdio だけで足りる

## DeskUse を選ぶとよい場合

- Windows だけで足りる
- クラウド上の AI アプリから、OAuth を使って HTTPS でパソコンに接続する必要がある
- 番号マーク、編集できるポリシーファイル、文書ツールを、1 つの Windows プログラムで使いたい
- クライアントの設定手順がまだエンドツーエンドで検証されていない、新しいプロジェクトであることを受け入れられる

## 関連ページ

- [すべての比較](./index.md)
- [DeskUse と Windows-MCP の比較](./windows-mcp.md)
- [DeskUse と Desktop Commander の比較](./desktop-commander.md)
- [Computer Use とは？AI が Windows パソコンを操作するしくみ](../concepts/computer-use.md)
