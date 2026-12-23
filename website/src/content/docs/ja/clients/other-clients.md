---
title: "その他の MCP クライアントを接続する：stdio、Streamable HTTP、OAuth"
description: "あらゆる MCP クライアント向けの汎用的な設定。stdio のコマンド、Streamable HTTP のエンドポイント、OAuth のディスカバリー、ローカルベアラートークン。"
sidebar:
  label: その他の MCP クライアント
  order: 110
---

ローカルのプログラムを起動できる MCP クライアントであれば、コマンド `C:\Tools\deskuse\deskuse.exe serve --stdio` で DeskUse を使えます。OAuth 2.1 付きの Streamable HTTP に対応したクライアントなら、代わりにエンドポイント `https://<name>.<tailnet>.ts.net/mcp` を使えます。

このページは、このサイトに専用のページがないクライアント（OpenCode など）と、クライアントを開発している人に向けたものです。`deskuse connect` はこれらのクライアントに対応していないため、サーバーは手動で追加します。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。以下の内容は、すべてサーバーのソースコードに基づいています。このサイトに専用のページがないクライアントとのエンドツーエンドの実行は、まだ誰も行っていません。
- **形式：** `mcpServers` のブロックは、多くのクライアントが使う一般的な形です。実際のファイルとキーは、お使いのクライアントのドキュメントに従ってください。
- **最終確認日：** 2026-12-03
- **プロトコルのドキュメント：** [Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)（Model Context Protocol のサイト）
:::

クライアントを試したら、[結果を報告](./index.md#report-your-result)してください。

## stdio

| 設定 | 値 |
| --- | --- |
| コマンド | `C:\Tools\deskuse\deskuse.exe`（絶対パス。名前だけで動くのは、フォルダーが `PATH` に含まれている場合に限られます） |
| 引数 | `serve`、`--stdio` |
| メッセージ | JSON-RPC 2.0。標準入出力で 1 行に 1 メッセージ |
| ログ | 標準エラー出力のみ。レベルは `config.json` の `log_level`、または環境変数 `RUST_LOG` で指定します |
| MCP のプロトコルバージョン | `2024-11-05`、`2025-03-26`（既定）、`2025-06-18`。それ以外のバージョンが要求された場合は `2025-03-26` になります |

一般的な `mcpServers` の形を使うクライアント向けに、JSON で書くと次のとおりです。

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

任意の引数：

| 引数 | 位置 | 効果 |
| --- | --- | --- |
| `--full-tools` | `--stdio` の後ろ | `deskuse` だけでなく、41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示します。[ツールリファレンス](../reference/tools.md)をご覧ください |
| `--config <path>` | `serve` の前 | 別の `config.json` を使います。そのファイルで別の指定をしない限り、`policy.yaml` やその他の状態ファイルも、そのファイルと同じフォルダーに置かれます |
| `--strict-approvals` | `--stdio` の後ろ | 承認を有効にします。高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、60 秒後に `APPROVAL_TIMEOUT` で失敗します |
| `--no-native-dialog` | `--stdio` の後ろ | Windows ダイアログを表示しません。`--strict-approvals` と組み合わせると、高リスクの操作はすべて、時間切れになった時点で拒否されます |
| `--no-guards` | `--stdio` の後ろ | 緊急停止のショートカットキー、マウスやキーボードに触れたときの一時停止、ライブオーバーレイをすべて無効にします。推奨しません |

`--config` を使う場合、引数は次のようになります。

```json
{
  "args": ["--config", "C:\\Tools\\deskuse\\my-config.json", "serve", "--stdio"]
}
```

stdio に頼る前に、[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。コンソールもトレイもありません。再開は画面上部のステータス表示で行い、承認の確認には Windows ダイアログで答えます。フラグの一覧は[コマンドラインリファレンス](../reference/cli.md)にあります。

## Streamable HTTP

サーバーを HTTP モードで起動します（`deskuse.exe` を引数なしで実行するか、`deskuse.exe serve` を実行します）。既定では `http://127.0.0.1:18765` で待ち受けます。既定のトンネルモード `auto` では、公開 HTTPS アドレス用のトンネルも起動します。パソコンに Tailscale クライアントがインストールされていて実行中の場合、`auto` はそのクライアントを使い、その Funnel を有効にします。ローカルだけで使う場合は、`--tunnel none` を付けます。公開アドレスについては[リモートアクセス](../guides/remote-access.md)をご覧ください。

| メソッドとパス | 動作 |
| --- | --- |
| `POST /mcp` | MCP のエンドポイント。JSON-RPC のメッセージ 1 つ、またはバッチ配列を受け付けます（`initialize` はバッチに含められません）。`initialize` は `Mcp-Session-Id` ヘッダーを返します。通知には `202` を返します |
| `GET /mcp` | 常に `405 Method Not Allowed`。サーバーから開始する SSE ストリームを提供していないため、SSE にしか対応していないクライアントは接続できません |
| `HEAD /mcp` | `200` と `Mcp-Protocol-Version: 2025-03-26` を返します（認証後） |
| `DELETE /mcp` | `Mcp-Session-Id` で指定したセッションを終了します |

応答は `application/json` です。リクエストの `Accept` ヘッダーに `text/event-stream` が含まれ、`application/json` も `*/*` も含まれていない場合に限り、サーバーはイベントが 1 つだけの `text/event-stream` の本文で応答します。`/mcp` へのリクエストにはすべてベアラートークンが必要で、本文を読む前に確認されます。詳しくは [HTTP エンドポイントと OAuth のリファレンス](../reference/http-api.md)をご覧ください。

## OAuth

トークンなしで `/mcp` にリクエストすると、`401` と次のヘッダーが返されます。

```text
WWW-Authenticate: Bearer resource_metadata="https://<name>.<tailnet>.ts.net/.well-known/oauth-protected-resource/mcp"
```

| ステップ | サーバーが提供するもの |
| --- | --- |
| ディスカバリー | 保護されたリソースのメタデータ（RFC 9728）を `/.well-known/oauth-protected-resource` と `/.well-known/oauth-protected-resource/mcp` で提供します。認可サーバーのメタデータ（RFC 8414）は `/.well-known/oauth-authorization-server` と、`openid-configuration` のパスでも提供します |
| 登録 | `POST /oauth/register` での Dynamic Client Registration（RFC 7591）。誰でも登録でき、レート制限があります。**Client ID Metadata Documents には対応していません**。クライアントは先に登録する必要があります。登録していないと、`GET /oauth/authorize` は認可ページの代わりに `400` とエラーページ（「この接続リクエストは受け付けられませんでした」）を返し、そこに `unknown or unregistered client_id` と表示されます |
| リダイレクト URI | `https://` のアドレス、または `127.0.0.1`、`localhost`、`::1` 上の `http://`。登録した値と、ポートまで含めて完全に一致するかを比較します |
| 認可 | `response_type=code` と PKCE `S256`（必須）を付けた `GET /oauth/authorize`。利用者は、パソコンに表示される 6 桁のペアリングコードを入力します。コードの有効期間は 10 分で、使えるのは 1 回だけです |
| トークン | `POST /oauth/token`。グラントタイプは `authorization_code` と `refresh_token`。クライアント認証は `none`、`client_secret_post`、`client_secret_basic` のいずれか |
| 有効期間 | アクセストークンは 12 時間。リフレッシュトークンは 30 日で、更新のたびにローテーションされます。新しいペアが返され、古いアクセストークンはすぐに使えなくなります |
| 取り消し | `POST /oauth/revoke` |

スコープ（`mcp:desktop`、`mcp:system`、`mcp:tools`）は提示されますが、実際には適用されません。有効なトークンであれば、どれでもすべてのツールを呼び出せます。トークンは、データフォルダーに暗号化されずに保存されます。フロー全体とその制限については、[リモート認証](../concepts/remote-auth.md)をご覧ください。

登録ができないクライアントのために、`config.json` には静的なクライアント（`auth.static_client_id` と `auth.static_client_secret`）が用意されています。ただし、そのリダイレクト URI は `https://gemini.google.com` と `http://127.0.0.1` に固定されているため、使えるクライアントはほとんどありません。

## トンネルなしのローカル HTTP

同じパソコン上のクライアントは、OAuth の代わりに固定のベアラートークンを使って `http://127.0.0.1:18765/mcp` を呼び出せます。

1. トンネルなしでサーバーを起動します：`C:\Tools\deskuse\deskuse.exe serve --tunnel none`。
2. `%LOCALAPPDATA%\DeskUse\config.json` を開き、`auth.local_bearer_token` の値（`wu_` で始まります）をコピーします。
3. クライアントに、URL `http://127.0.0.1:18765/mcp` とヘッダー `Authorization: Bearer <local_bearer_token>` を設定します。

このトークンが受け付けられるのは、ループバックへの直接の接続だけです。つまり、`127.0.0.1`、`localhost`、`::1` からの接続で、`Host` ヘッダーがループバックであり、`X-Forwarded-For` のようなプロキシヘッダーが付いていない場合に限られます。同梱の Tailscale サイドカーを経由した場合は使えません。ほかのトンネルを経由した場合にも拒否されるかどうかは、テストしていません（[詳細](../guides/remote-access.md#what-gets-exposed)）。

stdio と違い、このモードにはコンソールとトレイがあるため、そこから再開したり、承認プロンプトに答えたり、AI の動作を確認したり、設定を変更したりすることもできます。トークンは平文で保存されており、あなたの Windows アカウントで動くプログラムなら、どれでもトークンを読み取ってサーバーを呼び出せます。[セキュリティモデル](../concepts/security-model.md)をご覧ください。

## クライアントに必要な対応

- **stdio：** 引数を付けてプログラムを起動し、改行区切りの JSON-RPC を標準入出力でやり取りできること。または、`POST` による **Streamable HTTP**。SSE にしか対応していないクライアントは動作しません。
- **リモートで使う場合：** PKCE `S256` を使う OAuth 2.1 の認可コードフロー、Dynamic Client Registration、利用者がペアリングコードを入力するブラウザーでの手順。
- **ツールの結果に含まれる画像：** 観測では、スクリーンショット（既定は JPEG）が MCP の `image` アイテムとして返され、番号付きの要素一覧を含むテキストのアイテムが一緒に付きます。画像を捨てるクライアントでも、テキストは受け取れます。
- **ツール：** 既定では、`action` パラメーターを持つ `deskuse` というツール 1 つです。サーバーは、リソース、プロンプト、進捗通知を送りません。

## 結果を報告する

クライアント名とバージョンを添えて、[結果を報告](./index.md#report-your-result)してください。そのクライアント専用のページを用意できるようになります。

関連：[すべてのクライアント](./index.md) · [コマンドラインリファレンス](../reference/cli.md) · [リモートアクセス](../guides/remote-access.md)
