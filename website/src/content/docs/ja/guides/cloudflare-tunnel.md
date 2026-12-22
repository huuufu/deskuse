---
title: "Tailscale の代わりに Cloudflare Tunnel を使う"
description: DeskUse を、テスト用の Cloudflare クイックトンネルや、自分のドメインの名前付きトンネルの背後で動かす方法と、OAuth クライアントにとって変わることを説明します。
sidebar:
  label: Cloudflare Tunnel
  order: 70
---

Tailscale の代わりに Cloudflare を通じて DeskUse を公開するには、一時的な `trycloudflare.com` のテスト用アドレスでよければ `--tunnel quick` を付けて起動し、自分のドメインで提供するなら `config.json` に Cloudflare の名前付きトンネルのトークンを設定します。

DeskUse は独立したプロジェクトであり、Cloudflare とも Google とも提携関係はありません。Gemini アプリで使う場合は、まずお使いのアカウントで[カスタムアプリを追加できるか](../clients/gemini-app.md#who-can-use-this-today)を確認してください（現在 Google は、18 歳以上、米国内、個人アカウント、History（履歴）がオン、英語で利用、を条件にしています）。

どちらのモードにも Cloudflare の `cloudflared.exe` が必要ですが、これは DeskUse のダウンロードには含まれていません。サーバーは、`config.json` の `tunnel.cloudflared_path`、`C:\Program Files (x86)\cloudflared\`、`C:\Program Files\cloudflared\`、`PATH` の順にこれを探します。[リモートアクセス](./remote-access.md)で説明している、公開されるもの、ペアリングコード、制限事項は、ここでもすべて当てはまります。

:::danger[パソコンへの公開エンドポイントになります]
ペアリングを完了した人は誰でも、サーバーのすべてのアクションを使えます。しかも、承認プロンプトは既定で無効です。先に[リモートアクセス](./remote-access.md#what-gets-exposed)と[セキュリティモデル](../concepts/security-model.md)を読んでください。
:::

## モードを選ぶ

| | クイックトンネル | 名前付きトンネル |
|---|---|---|
| Cloudflare アカウント | 不要 | 必要（ドメインを Cloudflare に追加済みであること） |
| アドレス | `https://<random>.trycloudflare.com/mcp` | `https://<your hostname>/mcp` |
| 再起動後のアドレス | **毎回変わる** | 変わらない |
| 用途 | テスト | 日常的な利用 |

Cloudflare の [Quick Tunnels のページ](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/)（2026-12-03 に確認）によると、クイックトンネルはテストと開発のためのもので、同時に処理できるリクエストは最大 200 件、Server-Sent Events には対応しておらず、稼働時間の保証もありません。サーバーは MCP のリクエストに普通の JSON で応答するため、Server-Sent Events は必要ありません。

**Cloudflare から見えるもの。** どちらのモードでも、リクエストは Cloudflare のネットワークを通ります。Cloudflare のドキュメントによると、Cloudflare はオリジンへ転送するリクエストに独自の HTTP ヘッダーを付け加えます。Funnel についての Tailscale の説明とは違い、Cloudflare のトンネルの概要には、Cloudflare のサーバーが通信を読めないとは書かれていません。TLS がどこで終端されるのかも、このプロジェクトでは確認できていません。アクセストークンや、認可ページで入力するペアリングコードを含め、リクエストの内容は Cloudflare から見えるものとして考えてください。

## クイックトンネル

1. Cloudflare のドキュメント（[Quick Tunnels のページ](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/)からリンクされています）に従って、`cloudflared` をインストールします。
2. サーバーを起動します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe serve --tunnel quick --open-ui
   ```

   サーバーは、データフォルダー内の専用の `cf_quick_home` フォルダーを使って `cloudflared tunnel --no-autoupdate --protocol http2 --url http://127.0.0.1:18765` を実行し、cloudflared の出力からアドレスを読み取ります。
3. コンソールかターミナルから MCP URL をコピーします。コンソールの **接続** 画面では URL の上に **インターネット（一時アドレス）** と表示され、トレイのツールチップには **一時的な公開アドレス** と表示されます。
4. その URL をクライアントに追加し、6 桁のコードでペアリングします。

次に起動したときには、アドレスが変わっています。古いアドレスを保存しているクライアントは動かなくなります。Gemini アプリの場合は、カスタムアプリを削除して新しい URL を追加し、ペアリングし直す必要があります。

既定のモードである `auto` でも、Tailscale クライアントもサイドカーも見つからず、`cloudflared.exe` が見つかった場合は、クイックトンネルが使われます（[`auto` によるトンネルの選び方](./remote-access.md#how-auto-chooses-a-tunnel)を参照）。そのようなパソコンでは、`--tunnel` を付けずに既定の設定で起動したサーバーは、アカウントもサインインもなしに、すぐにインターネットから到達できる状態になります。その場合にサーバーを守るのは、OAuth とペアリングコードだけです。

## 自分のドメインで名前付きトンネルを使う

トンネルは Cloudflare 側で作成し、DeskUse はそのトンネルのトークンを使って `cloudflared` を実行します。

1. Cloudflare のダッシュボードで **Networking** > **Tunnels** に移動し、トンネルを作成します。Cloudflare では、あらかじめドメインを Cloudflare に追加しておく必要があります。
2. トンネルの **Routes** タブを開いて **Add route** > **Published application** を選び、サブドメインを入力してドメインを選び、サービスの URL を `http://127.0.0.1:18765`（または `server.port` の値）に設定します。
3. トンネルのトークンをコピーします。場所は、Cloudflare の [tunnel permissions のページ](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/remote-tunnel-permissions/)で説明されています。コネクターのインストールコマンドの中にある、`eyJ…` で始まる長い値がトークンです。コマンドをテキストエディターにコピーし、そこからトークンを取り出してください。**インストールコマンドは実行しないでください。** `cloudflared` は DeskUse が自分で起動します。
4. DeskUse を停止し、`config.json`（既定では `%LOCALAPPDATA%\DeskUse\config.json`）を開いて、`tunnel` セクションに次のキーを設定します。

   ```json title="config.json (tunnel section only)"
   {
     "tunnel": {
       "enabled": true,
       "mode": "named",
       "named_tunnel_token": "<token>",
       "public_hostname": "<subdomain>.<your-domain>"
     }
   }
   ```

   既存のキーを編集し、ファイル全体は置き換えないでください。`config.json` は起動時にしか読み込まれません。`config` コマンドではモードを設定できます（`config --tunnel-mode named`）が、トークンやホスト名を設定するオプションはありません。
5. サーバーを起動します。サーバーは `cloudflared tunnel --no-autoupdate run --token <token>` を実行し、MCP URL として `https://<public_hostname>/mcp` を表示します。

知っておきたい点は次のとおりです。

- **表示されるアドレスは検証されません。** サーバーは、`public_hostname` に設定した値をそのまま表示します。Cloudflare で作成したルートと一致していなければ、クライアントには誤ったアドレスが伝わります。別のネットワークから `https://<your hostname>/health` を開いて確認してください。
- **`auto` は名前付きトンネルを優先します。** `config.json` にトークンがあれば、モード `auto` は Tailscale のどの選択肢よりも先にこれを使います。
- **トークンは認証情報です。** Cloudflare によると、トークンを持っている人なら誰でもそのトンネルを実行できます。トークンは `config.json` に平文で保存され、コマンドラインで `cloudflared` に渡されるため、パソコン上のほかのプログラムから読み取れます。漏えいした場合は、ダッシュボードでトークンを更新し、`config.json` も書き換えてください。
- **無効にするには**、1 回だけなら `serve --tunnel none`、恒久的には `config --tunnel-mode none` を使います。トークンは `config.json` に残るため、`named_tunnel_token` も空にしてください。そうしないと、`auto` が名前付きトンネルを再び起動します。

## 独自のリバースプロキシ

独自のトンネルやリバースプロキシ（たとえば Windows サービスとして動かす `cloudflared`）を使う場合は、DeskUse をトンネルなしで起動し、公開アドレスを設定します。

```powershell
C:\Tools\deskuse\deskuse.exe config --tunnel-mode none
C:\Tools\deskuse\deskuse.exe config --public-base-url https://<your hostname>
```

サーバーは、各リクエストの `X-Forwarded-Host`（または `Host`）と `X-Forwarded-Proto` ヘッダーから OAuth のメタデータを組み立てます。`server.public_base_url` が使われるのは、ローカルのホスト名でリクエストが届いた場合だけです。そのため、プロキシは公開ホスト名をサーバーに渡す必要があります。渡さないと、クライアントは誤ったアドレスに誘導されます。

:::caution[コンソールを非公開に保つ]
ローカルコンソールとその API がリクエストを受け付けるのは、ループバック接続から来ていて、`X-Forwarded-Host`、`X-Forwarded-For`、`X-Forwarded-Proto`、`CF-Connecting-IP`、`Forwarded` のどのヘッダーも付いておらず、`Host` がループバックである場合だけです。`local_bearer_token` が `/mcp` で受け付けられるかどうかも、同じテストで決まります。Cloudflare は、オリジンに送るリクエストに `CF-Connecting-IP` と `X-Forwarded-For` を付け加えると文書化しています（[Cloudflare HTTP headers](https://developers.cloudflare.com/fundamentals/reference/http-headers/)）。これがトンネルの通信にも当てはまるなら、そうしたリクエストは意図どおりテストを通りません。ただし、そのページはトンネルについて特に触れておらず、このプロジェクトでもトンネル経由ではテストしていません。これらのヘッダーをすべて取り除き、`Host` を `127.0.0.1` に書き換えるプロキシを使うと、コンソールとローカルベアラートークンにインターネットから到達できるようになってしまいます。プロキシをそのように設定しないでください。また、プロキシで選べるなら、コンソールのパス（`/`、`/ui`、`/api/local/`）はそもそも転送しないでください。
:::

この構成は、どのプロキシでもテストされていません。

## OAuth クライアントにとって変わること

- **アドレスが変われば、設定もやり直しです。** クライアントは、渡されたアドレスを保存します。クイックトンネルを起動するたびにそうなるように、アドレスが変わったら、新しい URL でサーバーをクライアントに追加し直してください。クライアントが登録し直し、あなたがもう一度ペアリングします。以前に発行されたトークンは、アドレスに関係なく、失効するか[取り消す](../concepts/remote-auth.md#revoke-access)まで有効です。
- **クライアントごとのレート制限**には、`X-Forwarded-For` の最後のエントリーが使われます。Cloudflare のヘッダーに関するドキュメントからすると、Cloudflare の背後では、それは Cloudflare から見た訪問者のアドレスになります（未検証）。
- **ホスト名。** `.trycloudflare.com` で終わるホストは、常に `https` として扱われます。自分のドメインの場合、サーバーは `X-Forwarded-Proto` を使い、このヘッダーがなければ `https` とみなします。
- **Gemini アプリ**がどのホスト名を受け付けるかは、文書化されていません。[Gemini アプリを使う](../clients/gemini-app.md)をご覧ください。

関連：[Tailscale によるリモートアクセス](./remote-access.md) · [リモート認証](../concepts/remote-auth.md) · [設定リファレンス](../reference/config.md) · [ハウツーガイド](./index.md)
