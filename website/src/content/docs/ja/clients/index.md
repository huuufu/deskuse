---
title: "AI クライアントの接続：クライアント別の MCP 設定"
description: "Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline、Gemini アプリの MCP 設定と検証状況。"
sidebar:
  label: 概要
  order: 0
---

AI クライアントを接続するには、クライアントの MCP 設定に DeskUse を追加します。同じパソコン上のクライアントは stdio でサーバーを自分で起動し、ベンダーのクラウドで動くクライアントは OAuth 付きの HTTPS でサーバーに接続します。

MCP（Model Context Protocol）は、AI クライアントがツールを呼び出すためのプロトコルです。どちらの接続方法でも提供されるツールは同じで、既定では `deskuse` の 1 つ、`--full-tools` を付けると 35 個のツール（`deskuse` と、34 個の個別のツール）です。

## ローカルとリモートのどちらを使うか

| AI クライアントが動く場所 | 使う接続 | 必要なもの |
| --- | --- | --- |
| 同じ Windows パソコン上（Claude Code、Claude Desktop、Cursor、VS Code、Codex、Gemini CLI、Antigravity、Cline） | **ローカル（stdio）。** クライアントが `deskuse.exe serve --stdio` を起動します | `deskuse.exe` のフルパス。アカウント、トンネル、開放するポートはいずれも不要です |
| ベンダーのクラウド上（Gemini アプリ、claude.ai） | **リモート（Streamable HTTP + OAuth）。** クライアントがあなたの MCP URL を呼び出します | 公開 HTTPS アドレスを持ち、HTTP モードで動いている DeskUse と、パソコンに表示される 6 桁のペアリングコード。[リモートアクセス](../guides/remote-access.md)をご覧ください |

両方に対応しているクライアントなら、まずローカルから始めてください。関わる仕組みが少なくて済みます。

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

ほとんどのローカルクライアントは、次のブロックを受け付けます。キーの名前は各クライアントのページに従ってください（多くのクライアントでは `mcpServers` です）。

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
| `--full-tools` | `deskuse` だけでなく、35 個のツール（`deskuse` と、34 個の個別のツール）を一覧表示します |
| `--strict-approvals` | 高リスクの操作の前に確認します。ただし stdio モードには確認を表示する手段がないため、先に [stdio モードの制限](#limits-of-stdio-mode)をお読みください |

別の設定ファイルを使うには、`"serve"` の前に `"--config", "C:\\path\\to\\config.json"` を入れます。[コマンドラインリファレンス](../reference/cli.md)をご覧ください。

## stdio モードの制限

stdio モードでは、クライアントが `deskuse.exe serve --stdio` を起動し、標準入出力でメッセージをやり取りします。このときサーバーは、自分のウィンドウを一切持たずに動きます。そのため、次のような制約があります。

- **コンソールもトレイアイコンもありません。** ペアリングコード、トンネル、OAuth もありません。stdio ではどれも必要ないためです。
- **再開できません。** 緊急停止（<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> または <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>）のあと、または AI がクリックや入力をしている最中にあなたがマウスやキーボードを使ったあとは、サーバーは状態の確認を除くすべてのアクションを拒否します。再開と停止の操作はコンソールとトレイにしかないため、続けるには、クライアントから MCP サーバーを再起動するか、クライアント自体を再起動します。（AI の 2 つのアクションの合間にマウスやキーボードを使った場合は、GUI 操作が 1.5 秒間止まるだけで、自然に解除されます。）
- **承認プロンプトは表示されません。** 承認は既定で無効なので、高リスクの操作は確認なしで実行されます。`--strict-approvals` を付けても確認を表示する手段がないため、高リスクの操作はすべて 60 秒後に `APPROVAL_TIMEOUT` で失敗します。
- **リクエストは一度に 1 つずつです。** サーバーは、現在のリクエストに応答し終えてから次のリクエストを読み込みます。ある呼び出しが待っている間（たとえば、`timeout_ms`（既定は 30 秒）まで待つ `shell_start` や、来るはずのない承認を 60 秒待つ高リスクの操作）は、`ping` や状態確認の呼び出しを含め、後続のリクエストもすべて待たされます。HTTP モードではリクエストは並行して処理され、互いに待ち合うのは GUI 操作だけです。
- **ショートカットキーは最初のインスタンスが受け取ります。** 緊急停止のショートカットキーは、最初にそれを登録した DeskUse のプロセスのものになります。HTTP サーバーや別の stdio インスタンスがすでに動いていると、新しいプロセスはショートカットキーを登録できず、ショートカットキーを押すと、代わりにもう一方のインスタンスが止まります。登録の失敗は、サーバーのログに 1 行出るだけです。
- **設定は共有されます。** `--config` を指定しない場合、stdio のプロセスは HTTP サーバーと同じ `config.json` と `policy.yaml`（`%LOCALAPPDATA%\DeskUse` 内）を読み込み、初回の実行時にそれらを作成します。
- **ログは標準エラー出力に出ます。** どこで読めるかはクライアントによって異なります。各クライアントのページに記載しています。

両方のモードでの既定の動作は[セキュリティモデル](../concepts/security-model.md)を、停止と再開の詳細は[AI の操作を止める](../concepts/human-control.md)をご覧ください。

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
