---
title: "AI クライアントの接続：クライアント別の MCP 設定"
description: "Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline、Gemini アプリの MCP 設定と検証状況。"
sidebar:
  label: 概要
  order: 0
---

このパソコン上の AI クライアントを接続するには、`deskuse.exe connect` を実行してクライアントの MCP 設定に DeskUse を追加するか、手動で追加します。ベンダーのクラウドで動くクライアントは、OAuth 付きの HTTPS でパソコンに接続します。

MCP（Model Context Protocol）は、AI クライアントがツールを呼び出すためのプロトコルです。どちらの接続方法でも提供されるツールは同じで、既定では `deskuse` の 1 つ、`--full-tools` を付けると 41 個のツール（`deskuse` と、40 個の個別のツール）です。

## ローカルとリモートのどちらを使うか

| AI クライアントが動く場所 | 使う接続 | 必要なもの |
| --- | --- | --- |
| 同じ Windows パソコン上（Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline） | **ローカル（stdio）。** クライアントが `deskuse.exe serve --stdio` を起動します | `deskuse.exe` のフルパス。アカウント、トンネル、開放するポートはいずれも不要です |
| ベンダーのクラウド上（Gemini アプリ、claude.ai） | **リモート（Streamable HTTP + OAuth）。** クライアントがあなたの MCP URL を呼び出します | 公開 HTTPS アドレスを持ち、HTTP モードで動いている DeskUse と、パソコンに表示される 6 桁のペアリングコード。[リモートアクセス](../guides/remote-access.md)をご覧ください |

両方に対応しているクライアントなら、まずローカルから始めてください。関わる仕組みが少なくて済みます。

## コマンド 1 つで追加する

```powershell
C:\Tools\deskuse\deskuse.exe connect
C:\Tools\deskuse\deskuse.exe connect cursor
```

1 行目は、このパソコンで見つかった AI クライアントを一覧表示します。2 行目は、そのうちの 1 つに DeskUse を追加します。追加したら、クライアントを再起動してください。対応しているのは、Claude Code、Claude Desktop、Codex、Cursor、VS Code（GitHub Copilot）、Gemini CLI、Antigravity、Cline です。コマンドで使う名前、書き込まれる内容、外す方法は、[`connect`](../reference/cli.md#connect) で説明しています。

DeskUse を単独で起動している場合は、[コンソール](../guides/autostart-and-tray.md#the-local-console)のボタンでも同じことができます。**接続**、**この PC のエージェント**の順に進んでください。

手動で設定する場合や、`connect` が対応していないクライアントの場合は、各クライアントのページをご覧ください。

## クライアント一覧

どの行も**導出・未検証**（ドキュメントとコードからの導出、未検証）です。設定形式はベンダーのドキュメントに、サーバーの動作はソースコードに基づいていますが、DeskUse を相手にクライアントをエンドツーエンドで動かした人はまだいません。[「未検証」の意味](#what-untested-means)をご覧ください。

| クライアント | ローカル | リモート | 設定の場所 | 設定形式の確度 | 最終確認日 |
| --- | --- | --- | --- | --- | --- |
| [Claude Code](./claude-code.md) | 対応 | 対応 | `claude mcp add`、またはプロジェクト内の `.mcp.json` | 高 | 2026-12-03 |
| [Claude Desktop と claude.ai](./claude-desktop.md) | 対応（Claude Desktop） | 対応（カスタムコネクター） | `%APPDATA%\Claude\claude_desktop_config.json`。コネクターは Claude の設定画面 | 高 | 2026-12-03 |
| [Gemini アプリ](./gemini-app.md) | 非対応 | 対応（カスタムアプリ） | Gemini ウェブアプリの設定 | 個別ページを参照 | 個別ページを参照 |
| [Cursor（Grok Build）](./cursor.md) | 対応 | 対応 | `~/.cursor/mcp.json` または `.cursor/mcp.json` | 中 | 2026-12-03 |
| [VS Code と GitHub Copilot](./vscode-copilot.md) | 対応 | 対応（サインインは未確認） | `~/.copilot/mcp-config.json`。旧形式は `.vscode/mcp.json` | 高 | 2026-12-03 |
| [Codex CLI と ChatGPT デスクトップアプリ](./codex.md) | 対応 | 対応 | `~/.codex/config.toml` または `codex mcp add` | 高（Codex CLI）、中（ChatGPT デスクトップアプリ） | 2026-12-03 |
| [Gemini CLI](./gemini-cli.md) | 対応 | 対応 | `~/.gemini/settings.json` | 高 | 2026-12-03 |
| [Antigravity](./antigravity.md) | 対応 | 対応 | `~/.gemini/config/mcp_config.json` | 中〜高 | 2026-12-03 |
| [Cline](./cline.md) | 対応 | 対応（サインインは未確認） | `cline_mcp_settings.json` | 中〜高 | 2026-12-03 |
| [Devin Desktop（旧 Windsurf）](./devin-desktop.md) | ベンダーの記載あり、設定例はまだなし | ベンダーの記載あり、設定例はまだなし | ベンダーの記載では `~/.config/devin/mcp_config.json`。Windows でのパスは未確認 | 低 | 2026-12-03 |
| [その他の MCP クライアント](./other-clients.md) | 汎用のコマンド | 汎用のエンドポイント | お使いのクライアントの MCP 設定 | 該当なし | 該当なし |

`~` はユーザープロファイルのフォルダーを表し、通常は `C:\Users\<you>` です。

## どのクライアントでも同じブロック

クライアントを手動で設定するときは、次のブロックを追加します。ほとんどのローカルクライアントが受け付けます。キーの名前は各クライアントのページに従ってください（多くのクライアントでは `mcpServers` です）。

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

Windows での注意点：

1. **`deskuse.exe` は絶対パスで指定します。** `deskuse.exe` とだけ書いて動くのは、そのフォルダーが `PATH` に含まれている場合に限られます。
2. **JSON ではバックスラッシュをエスケープします。** `C:\Tools\...` ではなく `C:\\Tools\\deskuse\\deskuse.exe` と書きます。バックスラッシュが 1 つだけだと、ファイルが無効になるか、パスが別のものに変わってしまいます。
3. **プログラムを `cmd /c` で包まないでください。** それが必要なのは、`npx` のような `.cmd` や `.bat` のランチャーだけです。`deskuse.exe` はネイティブプログラムです。
4. **置き換えずに追記します。** 設定ファイルがすでにある場合は、既存の `mcpServers` オブジェクトの中に `deskuse` のエントリーを追加します。
5. **引数の `serve --stdio` は残してください。** これがないと、プログラムはクライアントと通信する代わりに HTTP サーバーとトレイを起動します。しかも既定のトンネルモード `auto` によって、サーバーがインターネットに公開されることがあります。

任意の引数（`"--stdio"` の後ろに置きます）：

| 引数 | 効果 |
| --- | --- |
| `--full-tools` | `deskuse` だけでなく、41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示します |
| `--strict-approvals` | 高リスクの操作の前に、パソコン上の Windows ダイアログで確認します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください |

`deskuse connect` は、この 2 つを書き込みません。エントリーに手動で追加しても、あとでそのクライアントに対して `connect` を実行すると取り除かれます。[`config.json`](../reference/config.md) の `"compact_tool_mode": false` と `"autonomous_mode": false` には同じ効果があり、すべてのクライアントに適用されます。

別の設定ファイルを使うには、`"serve"` の前に `"--config", "C:\\path\\to\\config.json"` を入れます。[コマンドラインリファレンス](../reference/cli.md)をご覧ください。

## stdio モードの制限

stdio モードでは、クライアントが `deskuse.exe serve --stdio` を起動し、標準入出力でメッセージをやり取りします。このときサーバーは、AI の操作中に表示される[ライブオーバーレイ](../concepts/human-control.md#the-live-overlay)を除いて、自分のウィンドウを持たずに動きます。そのため、次のような制約があります。

- **コンソールもトレイアイコンもありません。** ペアリングコード、トンネル、OAuth もありません。stdio ではどれも必要ないためです。
- **再開はステータス表示で行います。** あなたが操作している間、画面上部のステータス表示に**再開**と**停止**のボタンが出ます。アクションの最中にマウスやキーボードを使ったあとは、入力が 10 秒間なければ、制御は自動的にも戻ります。緊急停止や手動操作への切り替えのあとは、**再開**を押す必要があります。ステータス表示はしばらくすると消え、AI が操作しようとするとまた現れます。ステータス表示をオフにしている場合（`control_guard.overlay.status: false`）や、`--no-guards` を付けてサーバーを起動した場合は、クライアントから MCP サーバーを再起動すると、一時停止や手動操作への切り替えが解除されます。緊急停止は、同じように止まっている DeskUse がほかに動いている間は、再起動しても続きます。その場合は、自分で起動した DeskUse（`deskuse.exe serve --tunnel none`）のトレイメニューで **AI 制御を再開**を選びます。[AI の操作の確認と停止](../concepts/human-control.md)をご覧ください。
- **承認の確認は Windows ダイアログに表示されます。** 承認は既定で無効なので、高リスクの操作は確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上のダイアログで確認を求めます。ダイアログで選べるのは、今回だけの許可か拒否だけです。「同種の操作を許可」はコンソールにしかありません。`--no-native-dialog` を付けると応答する場所がなくなり、高リスクの操作はすべて 60 秒後に `APPROVAL_TIMEOUT` で失敗します。
- **ツール呼び出しは一度に 1 つずつです。** ツール呼び出しは、届いた順に 1 つずつ実行されます。ある呼び出しが待っている間（たとえば、`timeout_ms`（既定は 30 秒）まで待つ `shell_start` や、あなたの承認を最大 60 秒待つ高リスクの操作）は、状態確認を含め、次のツール呼び出しも待たされます。その間も、`ping` などのほかのリクエストには応答し、クライアントは[呼び出しを取り消す](../concepts/human-control.md#taking-a-call-back)こともできます。HTTP モードでは呼び出しは並行して実行され、互いに待ち合うのはデスクトップに対するアクションだけです。
- **サーバーはクライアントとともに終了します。** サーバーを起動したアプリがアクションの途中で閉じられると、そのアクションも終わります。
- **複数のアプリが 1 つのデスクトップを共有します。** stdio で DeskUse を使うアプリは、それぞれ自分のサーバーを起動します。マウス、キーボード、ウィンドウ、クリップボードを使えるのは、一度に 1 つのサーバーだけです。ほかのサーバーは最大 45 秒待ち、それでも順番が来なければ、呼び出しは何も実行しないまま `TIMEOUT` で失敗します。画面を見るだけなら待ちません。[バックグラウンド](../guides/work-in-background.md)で作業する呼び出しも、ほとんどは待ちません。
- **1 つのショートカットキーですべて止まります。** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押すと、どのアプリが起動したものでも、デスクトップ上のすべての DeskUse が止まります。自分で起動した DeskUse のトレイメニューの**緊急停止**と、コンソールの**停止**も同じです。どれか 1 つで**再開**を押せば、同じ `deskuse.exe` ファイルから動いているものはすべて再開します。別のコピーから動いているものは、**再開**の付いたステータス表示を個別に出します。ステータス表示の**停止**で止まるのは、その表示を出しているサーバーだけです。DeskUse 以外のプログラムがこのショートカットキーを使っている間は、AI の作業中とその後の 1 分間だけ、AI を止められます。
- **設定は共有されます。** `--config` を指定しない場合、stdio のプロセスは HTTP サーバーと同じ `config.json` と `policy.yaml`（`%LOCALAPPDATA%\DeskUse` 内）を読み込み、初回の実行時にそれらを作成します。HTTP サーバーのコンソールで行った変更のうち、再起動なしで有効になるもの（「見るだけで操作しない」、オーバーレイの設定、「できるだけバックグラウンドで操作する」など）は、stdio のプロセスにもすぐに反映されます。
- **ログは標準エラー出力に出ます。** どこで読めるかはクライアントによって異なります。各クライアントのページに記載しています。

両方のモードでの既定の動作は[セキュリティモデル](../concepts/security-model.md)を、停止と再開の詳細は[AI の操作の確認と停止](../concepts/human-control.md)をご覧ください。

## 「未検証」の意味

各クライアントのページには、次の 2 つのラベルのどちらかが付いています。

| ラベル | 意味 |
| --- | --- |
| **検証済み** | 特定のバージョンの DeskUse を相手に、誰かがこのクライアントを実際に動かし、クライアントのバージョン、Windows のビルド、日付をページの「Tested with」（検証環境）欄に記録したもの |
| **導出・未検証** | 設定形式はベンダーのドキュメントに基づき、その確度を高・中・低で示したもの。サーバーの動作はソースコードに基づく。エンドツーエンドでは実行していない |

現在、すべてのクライアントのページが**導出・未検証**です。例に出てくる `.exe` のパスは、各ベンダーが文書化している形式をもとに組み立てたもので、ネイティブの Windows `.exe` の例を載せているベンダーのページはありません。クライアント製品とその設定ファイルは頻繁に変わるため、各ページには最終確認日と、ベンダー自身のページへのリンクも載せています。

## 結果を報告する

クライアントを設定したら、うまくいったかどうかを教えてください。うまくいった場合の報告も歓迎します。クライアント名とバージョン、DeskUse のバージョン（`deskuse.exe --version`）、stdio とリモートのどちらを使ったか、何が起きたかを書いて、[クライアント互換性レポート](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml)を作成してください。投稿する前に、ペアリングコード、トークン、公開 URL は削除してください。こうした情報がそろった報告によって、ページは未検証から検証済みに移ります。

次に読む：[クイックスタート](../start/quickstart.md) · [セキュリティモデル](../concepts/security-model.md) · [Gemini アプリ](./gemini-app.md)
