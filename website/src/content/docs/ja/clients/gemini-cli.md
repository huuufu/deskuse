---
title: "Gemini CLI の MCP 設定：Windows デスクトップを操作する"
description: "settings.json で Gemini CLI に DeskUse を追加します（stdio または httpUrl）。Antigravity CLI への移行についての注意も記載。"
sidebar:
  label: Gemini CLI
  order: 70
---

Gemini CLI から Windows デスクトップを操作できるようにするには、`C:\Tools\deskuse\deskuse.exe connect gemini-cli` を実行し、Gemini CLI を再起動します。

:::caution[Gemini CLI と Antigravity CLI]
Gemini CLI 自身のドキュメントには、「Unpaid tier and Google One users: Gemini CLI was replaced by Antigravity CLI on June 18th, 2026.」（無料枠と Google One のユーザーについては、2026 年 6 月 18 日に Gemini CLI が Antigravity CLI に置き換えられた）と書かれています。これに当てはまる場合は、代わりに [Antigravity](./antigravity.md) のページをご覧ください。Antigravity は、別のファイルと別のキーを使います。
:::

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Gemini CLI と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** `settings.json` の形式は確度「高」で、ベンダーのドキュメント（2026-10-06 更新のページ）に基づいています。stdio で `gemini mcp add` を使う 1 行の形式は確度「低」で、このページでは使っていません。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [MCP servers with Gemini CLI](https://geminicli.com/docs/tools/mcp-server/)
:::

DeskUse は、Google とは提携・関係のない独立したプロジェクトです。

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、Gemini CLI を再起動します。

```powershell
C:\Tools\deskuse\deskuse.exe connect gemini-cli
```

下に示すエントリーが、すべてのプロジェクトで使われる `~/.gemini/settings.json` に追加されます。ファイルのほかの部分は変わりません。そのあと Gemini CLI で `/mcp` と入力すると、サーバーとその状態が表示されます。コメントを含む `settings.json` は変更されないため、その場合は手動でエントリーを追加してください。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

### 手動で設定する

1. すべてのプロジェクトで使うには、`~/.gemini/settings.json`、つまり `%USERPROFILE%\.gemini\settings.json` を開くか、作成します。1 つのプロジェクトだけで使う場合は、プロジェクトフォルダー内の `.gemini\settings.json` を使います。
2. エントリーを追加します。ファイルにすでに設定や `mcpServers` オブジェクトがある場合は、その中に `deskuse` を追加します。ファイルを置き換えないでください。

   ```json title="%USERPROFILE%\\.gemini\settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. プロジェクトフォルダーで Gemini CLI を起動し、`/mcp` と入力します。各サーバーの状態とツールが表示されます。シェルから `gemini mcp list` を実行しても、同じ内容を確認できます。

**なぜ `gemini mcp add` を使わないのか？** 文書化されている形式は `gemini mcp add [options] <name> <commandOrUrl> [args...]` で、ページには `--` による区切りが記載されていません。Gemini CLI が `--stdio` を自分のオプションとして解釈するおそれがあります。この 1 行の形式で動くことを誰かが確認するまでは、上の JSON を使ってください。

### 信頼されていないフォルダーでの「Disconnected」

Gemini CLI が stdio サーバーをテストして接続するのは、現在のフォルダーが信頼済みの場合だけです。信頼されていないフォルダーでは、`deskuse` が Disconnected と表示されます。そのフォルダーで `gemini trust` を実行するか、信頼済みのフォルダーから Gemini CLI を起動してください。

## リモート接続の設定（HTTPS + OAuth）

これが必要なのは、Gemini CLI から別のパソコン上の DeskUse に接続する場合だけです。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. `httpUrl` でサーバーを追加します。Gemini CLI では、Streamable HTTP に `httpUrl` を使います。`url` にすると古い SSE トランスポートが選ばれますが、DeskUse は SSE を提供していません。

   ```json title="%USERPROFILE%\\.gemini\settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "httpUrl": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

   シェルから追加することもできます：`gemini mcp add -s user -t http deskuse https://<name>.<tailnet>.ts.net/mcp`。どちらの方法でも、URL は自分の MCP URL に置き換えてください。

3. Gemini CLI を起動します。サーバーが 401 を返すと、Gemini CLI はサインインの設定を検出して、自身を登録します（Dynamic Client Registration）。`/mcp auth deskuse` を実行してもかまいません。

4. ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

Gemini CLI のコールバックは `http://localhost:<random-port>/oauth/callback` で、サーバーはループバックアドレスへの `http://` のコールバックを受け付けます。トークンは `~/.gemini/mcp-oauth-tokens.json` に保存されます。これはベンダーのページとサーバーのコードから導いた内容で、エンドツーエンドでは実行していません。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

サーバーに `"trust": true` を設定しない限り、Gemini CLI はツールの呼び出しのたびに確認を求めます。ツールに慣れるまでは、`trust` をオフのままにしてください。DeskUse の承認は既定で無効なので、確認を受けられるのは Gemini CLI によるものだけです。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Gemini CLI とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。
- Gemini CLI のリクエストのタイムアウトは、既定で 10 分です（`"timeout": 600000`、単位はミリ秒）。

## うまくいかないとき

### `deskuse` が Disconnected と表示される

1. 信頼されていないフォルダーにいる場合は、`gemini trust` を実行します（上記参照）。
2. パスのバックスラッシュがすべて 2 つ重ねになっていて、パスが絶対パスであることを確認します。
3. コマンドを自分で実行して、エラー出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。

### リモートのサーバーに接続できない

エントリーで `url` ではなく `httpUrl` を使っているかを確認します。`url` を使うと古い SSE トランスポートが選ばれますが、DeskUse は SSE を提供していません。そのうえで、`/mcp auth deskuse` を実行してサインインします。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [Antigravity](./antigravity.md) · [Gemini アプリ](./gemini-app.md) · [クイックスタート](../start/quickstart.md)
