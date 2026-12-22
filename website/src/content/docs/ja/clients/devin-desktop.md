---
title: "Devin Desktop（旧 Windsurf）と DeskUse：MCP 設定の現状"
description: "Devin Desktop（旧 Windsurf）での DeskUse の対応状況。MCP サーバーの設定場所と、まだ確認が取れていないこと。"
sidebar:
  label: Devin Desktop（Windsurf）
  order: 100
---

Devin Desktop（旧 Windsurf）はローカルの stdio MCP サーバーに対応しているため、DeskUse を起動できるはずです。ただし、デスクトップ版のドキュメントには設定形式が示されていないため、このページにはまだ、そのまま使える設定例を載せていません。

:::caution[Windsurf は Devin Desktop になりました]
Windsurf の MCP のドキュメントは、現在 Devin Desktop のドキュメントにリダイレクトされます。製品名、メニュー、パスは今後も変わる可能性があります。設定する前に、下のベンダーのページを確認してください。
:::

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Devin Desktop と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「低」。ベンダーのデスクトップ版のページにはファイル名が書かれていますが、例は載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Devin Desktop: MCP](https://docs.devin.ai/desktop/cascade/mcp)
:::

## ベンダーが文書化していること

Devin Desktop の MCP のページ（2026-12-03 に確認）には、次のように書かれています。

- ローカルのエージェントは、stdio、Streamable HTTP、SSE の各トランスポートに対応し、「and OAuth for each」（それぞれで OAuth にも対応）としています。
- MCP サーバーは、Agents ウィンドウの **Customize** ページにある **MCPs** で追加・管理します。上部のセレクターでスコープを設定します。**This computer** ビューには読み込まれているサーバーが、**Available** ビューにはレジストリにあるサーバーが表示されます。
- スコープごとの設定ファイル：

  | スコープ | ファイル |
  | --- | --- |
  | プロジェクト、バージョン管理で共有 | `.devin/mcp_config.json` |
  | プロジェクト、個人用（git の管理対象外） | `.devin/mcp_config.local.json` |
  | ユーザー | `~/.config/devin/mcp_config.json` |

- エージェントは既定で、MCP ツールを呼び出すたびに承認を求めます。
- 保存された OAuth の資格情報の期限が切れると、サーバーに「Needs authentication」（認証が必要）と表示されます。**Authenticate** を選ぶと、ブラウザーでのサインインがもう一度行われます。

## 確認が取れていないこと

- **ファイルの形式。** デスクトップ版のページは、「MCP servers are configured in config files on your local machine」（MCP サーバーはローカルマシン上の設定ファイルで設定する）という一文から、[Devin CLI の設定ページ](https://docs.devin.ai/cli/extensibility/mcp/configuration)にリンクしています。そのページでは、ローカルのサーバーには `command` と `args` を、リモートのサーバーには `url` と `transport` を持つ `mcpServers` オブジェクトが文書化されています。Devin Desktop がまったく同じ形式を読み込むかどうかは書かれていません。
- **Windows でのパス。** デスクトップ版のページには `~/.config/devin/mcp_config.json` と、CLI のページには Windows 用として `%APPDATA%\devin\mcp_config.json` と書かれています。Devin Desktop が Windows でどちらを使うのかは、わかっていません。
- **DeskUse へのサインイン。** DeskUse は、Dynamic Client Registration と、認可ページでの 6 桁のペアリングコードを提供しています。Devin Desktop の OAuth のフローがこれで動くかどうかは、未検証です。

これらが確認されるまで、`deskuse connect` は Devin Desktop に対応しません。画面上でコマンドを入力できるようであれば、**Customize > MCPs** からサーバーを追加してください。DeskUse に必要な設定は、どのクライアントでも同じです。

| 設定 | 値 |
| --- | --- |
| コマンド | `C:\Tools\deskuse\deskuse.exe`（絶対パス） |
| 引数 | `serve`、`--stdio` |
| リモートの URL（リモートアクセスを使う場合） | `https://<name>.<tailnet>.ts.net/mcp`、Streamable HTTP |

Windows での注意点は[どのクライアントでも同じブロック](./index.md#the-same-block-everywhere)を、接続方法ごとの詳細は[その他の MCP クライアント](./other-clients.md)をご覧ください。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `--stdio` の後ろに `--full-tools` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Devin Desktop とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

## 確認にご協力ください

Windows で Devin Desktop を使っている方から短い報告をいただければ、このページを役立つものにできます。使ったファイルまたは画面、実際に動いた JSON、Devin Desktop のバージョンを教えてください。[結果を報告する](./index.md#report-your-result)

関連：[すべてのクライアント](./index.md) · [Cursor](./cursor.md) · [その他の MCP クライアント](./other-clients.md)
