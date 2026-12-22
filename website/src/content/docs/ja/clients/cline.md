---
title: "Cline の MCP 設定：Windows デスクトップを操作する"
description: "cline_mcp_settings.json で Cline に DeskUse を追加します。リモートのエンドポイントには type streamableHttp を指定します。"
sidebar:
  label: Cline
  order: 90
---

Cline から Windows デスクトップを操作できるようにするには、`C:\Tools\deskuse\deskuse.exe connect cline` を実行し、Cline を再起動します。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Cline と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「中〜高」。ベンダーのドキュメントに基づいています。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Configuring MCP servers](https://docs.cline.bot/mcp/configuring-mcp-servers)
:::

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、Cline を再起動します。

```powershell
C:\Tools\deskuse\deskuse.exe connect cline
```

下に示すエントリーが `~/.cline/data/settings/cline_mcp_settings.json`（`CLINE_MCP_SETTINGS_PATH` を設定している場合は、それが示すファイル）に追加されます。ファイルのほかの部分は変わりません。エディター拡張機能にサーバーが表示されない場合は、手動で設定してください。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

### 手動で設定する

1. `cline_mcp_settings.json` を開きます。
   - **エディター拡張機能：** Cline のパネルで、上部ツールバーにある MCP サーバーのアイコンを選び、**Configure** タブを開いて **Configure MCP Servers** をクリックします。
   - **Cline CLI：** ファイルは `~/.cline/data/settings/cline_mcp_settings.json` です。ただし、環境変数 `CLINE_MCP_SETTINGS_PATH` で別のパスが指定されている場合は、そちらになります。
2. `mcpServers` の中にエントリーを追加します。

   ```json title="cline_mcp_settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"],
         "disabled": false,
         "autoApprove": []
       }
     }
   }
   ```

3. ファイルを保存します。Cline の MCP サーバーの一覧に、サーバーが表示されます。

**最初は `autoApprove` を空のままにしてください。** ここに追加した名前は、すべて Cline が確認せずに実行します。DeskUse 自身の承認は既定で無効なので、統合ツール `deskuse` を `autoApprove` に入れると、クリック、シェルコマンド、ファイルの変更の前に確認するものが何もなくなります。

## リモート接続の設定（HTTPS + OAuth）

これが必要なのは、Cline から別のパソコン上の DeskUse に接続する場合だけです。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. `"type": "streamableHttp"` を指定して、リモート用のエントリーを追加します。

   ```json title="cline_mcp_settings.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "streamableHttp",
         "url": "https://<name>.<tailnet>.ts.net/mcp",
         "disabled": false,
         "autoApprove": []
       }
     }
   }
   ```

   `type` は省略しないでください。省略すると Cline は旧来の SSE トランスポートを使いますが、DeskUse は SSE を提供していません（SSE ストリームを開くリクエストには `405 Method Not Allowed` を返します）。エディターの **Remote Servers** タブでは、トランスポートの種類に **Streamable HTTP** を選びます。

3. サインインします。Cline が OAuth について文書化しているのは CLI だけです。`cline mcp` を実行し、サーバーに対して **Authorize OAuth** を使います。ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

未確認：エディター拡張機能が OAuth のサーバーにどのようにサインインするのかは、ベンダーのページに書かれていません。また、リモート接続は DeskUse ではまだ試されていません。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

`autoApprove` が空なら、Cline はツールの呼び出しのたびに確認を求めます。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Cline とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

## うまくいかないとき

### サーバーが起動しない、または応答しない

1. パスのバックスラッシュがすべて 2 つ重ねになっていて、パスが絶対パスであることを確認します。
2. 応答しないサーバーには、Cline の MCP 設定にある **Restart** を使います。
3. コマンドを自分で実行して、エラー出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。

### ツールの呼び出しがタイムアウトする

Cline の MCP 設定では、リクエストのタイムアウトを設定できます。ただし、ベンダーのページにはフィールド名も既定値も書かれていません。長いシェルコマンドは、短いタイムアウトを超えることがあります。

### リモートのサーバーにまったく接続できない

エントリーに `"type": "streamableHttp"` があるかを確認します。これがないと、Cline は SSE を試します。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [VS Code と GitHub Copilot](./vscode-copilot.md) · [Cursor](./cursor.md) · [クイックスタート](../start/quickstart.md)
