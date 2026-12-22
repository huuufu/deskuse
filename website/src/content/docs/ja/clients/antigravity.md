---
title: "Antigravity の MCP 設定：Windows を操作する MCP サーバーを接続する"
description: "mcp_config.json で Antigravity の CLI や IDE に DeskUse を設定します。ローカルのコマンドか、HTTPS の serverUrl を使います。"
sidebar:
  label: Antigravity
  order: 80
---

Antigravity を、Windows 向けの Computer Use（AI にパソコンを操作させること）を行う MCP サーバーに接続するには、`C:\Tools\deskuse\deskuse.exe connect antigravity` を実行し、Antigravity の MCP サーバーを再読み込みします。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Antigravity と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「中〜高」。ベンダーのドキュメントに基づいています。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Antigravity: MCP](https://antigravity.google/docs/mcp?tab=cli)
:::

Gemini CLI のドキュメントによると、無料枠と Google One のユーザーについては、2026-06-18 に Gemini CLI が Antigravity CLI に置き換えられました。両者は別のファイルとキーを使います。Gemini CLI については [Gemini CLI](./gemini-cli.md) をご覧ください。DeskUse は、Google とは提携・関係のない独立したプロジェクトです。

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、MCP サーバーを再読み込みします（下の手順 3）。

```powershell
C:\Tools\deskuse\deskuse.exe connect antigravity
```

手順 2 のエントリーが、CLI と IDE がすべてのプロジェクトで読み込む `~/.gemini/config/mcp_config.json` に追加されます。ファイルのほかの部分は変わりません。Antigravity App は別のファイルを使うことがあります。その場所の調べ方は手順 1 にあります。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

### 手動で設定する

1. 設定ファイルの場所を確認します。

   | 対象 | ファイル |
   | --- | --- |
   | Antigravity の CLI と IDE、すべてのプロジェクト | `~/.gemini/config/mcp_config.json`、つまり `%USERPROFILE%\.gemini\config\mcp_config.json` |
   | CLI と IDE、1 つのワークスペース | ワークスペースのフォルダー内の `.agents\mcp_config.json` |
   | Antigravity App | **MCP Servers** セクションのヘッダーにある **Copy Config File Path** を使います |

   IDE では、エージェントのサイドパネル上部にある **…** メニューを開き、**MCP Servers**、**Manage MCP Servers**、**View raw config** の順に選んで開くこともできます。

2. エントリーを追加します。ファイルにすでに `mcpServers` オブジェクトがある場合は、その中に `deskuse` を追加します。

   ```json title="%USERPROFILE%\\.gemini\config\mcp_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. 再読み込みします。
   - **CLI：** `/mcp` と入力して <kbd>Enter</kbd> を押します。オーバーレイにサーバーの状態が表示され、設定の再読み込みや接続ログの確認ができます。
   - **App：** **Customizations**、**Installed**、**MCP Servers** の順に開き、サーバーの **More actions**（⋮）> **Restart** を使います。

Antigravity は、サーバーが接続してツールの一覧を返すまで最大 300 秒、各ツールの呼び出しについては最大 180 秒待ちます。エントリーに正の値の `timeoutSeconds` を指定すると、両方の制限がその値に置き換わります。

## リモート接続の設定（HTTPS + OAuth）

これが必要なのは、Antigravity から別のパソコン上の DeskUse に接続する場合だけです。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. `serverUrl` でサーバーを追加します。Antigravity は `httpUrl`（Gemini CLI のキー）に対応しておらず、Streamable HTTP を必須としています。DeskUse が使うのも Streamable HTTP です。

   ```json title="%USERPROFILE%\\.gemini\config\mcp_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "serverUrl": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. Antigravity がサインインを始めると、ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

Antigravity は、クライアントの資格情報を次の順で選びます。手動で設定したクライアント、サーバーが対応していれば Client ID Metadata Document、そして Dynamic Client Registration です。DeskUse が提供するのは Dynamic Client Registration だけなので、Antigravity は最終的にこちらを使うと予想されます。App、CLI、IDE でのリダイレクト URI は `https://antigravity.google/oauth-callback` です。これはあなたのパソコン上のアドレスではなく Antigravity 自身のウェブサイトにあるページで、認可ページで応答したあとにブラウザーが移動する先です。サーバーは、登録された `https://` のリダイレクト URI であれば、どれでも受け付けます。これはベンダーのページとサーバーのコードから導いた内容で、エンドツーエンドでは実行していません。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Antigravity は既定で MCP ツールを Ask モードで実行し、呼び出しのたびに確認を求めます。ただし、権限ポリシーにそのツールやサーバーについてのルールがある場合は別です。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Antigravity とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

## うまくいかないとき

### サーバーに接続できない

1. `/mcp`（CLI）または MCP Servers セクション（App）を開き、接続ログを読みます。
2. パスのバックスラッシュがすべて 2 つ重ねになっていて、パスが絶対パスであることを確認します。
3. コマンドを自分で実行して、エラー出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。

### `httpUrl` を使ったリモートのエントリーが機能しない

Antigravity は `httpUrl` に対応していません。キーの名前を `serverUrl` に変更してください。

### `unknown or unregistered client_id`

ブラウザーには認可ページではなく、DeskUse の「この接続リクエストは受け付けられませんでした」というページが開き、「サーバーからのメッセージ」の下にこのテキストが表示されます。これは、クライアントが先に Dynamic Client Registration で登録していないことを意味します。ここに至った手順を添えて報告してください。[結果を報告する](./index.md#report-your-result)をご覧ください。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [Gemini CLI](./gemini-cli.md) · [Gemini アプリ](./gemini-app.md) · [クイックスタート](../start/quickstart.md)
