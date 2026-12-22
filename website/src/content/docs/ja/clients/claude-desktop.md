---
title: "Claude Desktop と claude.ai で Windows パソコンを操作する：Computer Use の設定"
description: "Claude Desktop（claude_desktop_config.json）と claude.ai（OAuth 付き HTTPS のカスタムコネクター）に DeskUse を接続します。"
sidebar:
  label: Claude Desktop と claude.ai
  order: 20
---

Claude Desktop に Windows パソコンを操作させるには、`C:\Tools\deskuse\deskuse.exe connect claude-desktop` を実行してアプリを再起動します。claude.ai から使うには、DeskUse の HTTPS アドレスをカスタムコネクターとして追加します。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Claude Desktop や claude.ai と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「高」。ベンダーのドキュメントに基づいています。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)（Claude Desktop）、[Add a connector that isn't in the directory](https://claude.com/docs/connectors/custom/remote-mcp)（claude.ai）
:::

| 使うもの | 接続 | 該当する節 |
| --- | --- | --- |
| 同じ Windows パソコン上の Claude Desktop | ローカル（stdio） | [ローカル接続の設定](#local-setup-claude-desktop) |
| ブラウザーで使う claude.ai、または別のパソコン上のサーバーに接続する Claude Desktop | リモートのカスタムコネクター | [リモート接続の設定](#remote-setup-claudeai-custom-connector) |

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（Claude Desktop）

次のコマンドを実行してから、Claude Desktop を完全に終了し、もう一度起動します（下の手順 3）。

```powershell
C:\Tools\deskuse\deskuse.exe connect claude-desktop
```

手順 2 のエントリーが `%APPDATA%\Claude\claude_desktop_config.json` に追加されます。ファイルのほかの部分は変わりません。サーバーが追加されたことを確認する方法は、手順 4 にあります。アプリがパッケージ（MSIX。Microsoft Store 版など）で、このファイルの独自のコピーを持っている場合は、そちらに追加されます。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

### 手動で設定する

1. Claude Desktop で、アプリのメニューから **Settings** を開き（チャット内のアカウント設定ではありません）、**Developer**、**Edit Config** の順に選びます。`%APPDATA%\Claude\claude_desktop_config.json` が開きます。ファイルがなければ作成されます。
2. `deskuse` のエントリーを追加します。ファイルにすでに `mcpServers` オブジェクトがある場合は、ファイルを置き換えずに、その中にエントリーを追加します。

   ```json title="%APPDATA%\Claude\claude_desktop_config.json"
   {
     "mcpServers": {
       "deskuse": {
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

3. ファイルを保存し、Claude Desktop を完全に終了してから、もう一度起動します（ウィンドウを閉じただけでは動き続けることがあります。通知領域にアイコンがある場合は、そこから終了してください）。このファイルが読み込まれるのは起動時だけです。
4. チャットで、メッセージ入力欄の左下にある **Add files, connectors, and more** メニュー（ファイルやコネクターなどを追加するメニュー）を開き、**Connectors** にポインターを合わせて **Manage connectors** を選びます。`deskuse` が、そのツールとともに一覧に表示されるはずです。

Claude Desktop は MCP のログを `%APPDATA%\Claude\logs` に書き込みます。接続の問題は `mcp.log` に、サーバー自身の出力は `mcp-server-deskuse.log` に記録されます。PowerShell で表示するには、次のコマンドを使います。

```powershell
type "$env:AppData\Claude\logs\mcp*.log"
```

:::caution[Microsoft Store や MSIX でインストールした場合]
2026 年のコミュニティの報告によると、MSIX パッケージとしてインストールされた Claude Desktop は、`%APPDATA%\Claude\` ではなく、`%LOCALAPPDATA%\Packages\Claude_<id>\LocalCache\Roaming\Claude\` の下にあるコピーから設定を読み込むことがあるようです。`deskuse connect` は、このコピーがあればそちらを使います。実際のアプリでは試していません。完全に再起動してもサーバーが表示されない場合は、両方のファイルを確認してください。
:::

## リモート接続の設定（claude.ai のカスタムコネクター）

カスタムコネクターを追加すると、Claude はあなたのパソコンからではなく、Anthropic のクラウドからサーバーに接続します。そのため、アドレスはパブリックなインターネットから、ポート 443 の HTTPS で到達できる必要があります。DeskUse が用意できる Tailscale Funnel のアドレスは、この要件を満たします。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. Free、Pro、Max、Ultra のプランでは、[コネクターディレクトリ](https://claude.ai/customize/connectors)を開き、**Add**、**Add custom connector** の順に選びます。Team と Enterprise のプランでは、Owner が **Organization settings > Connectors** でカスタムコネクターを追加し、メンバーはそれぞれ自分のアカウントで接続します。
3. 名前と MCP サーバーの URL（例：`https://<name>.<tailnet>.ts.net/mcp`）を入力し、**Continue** をクリックします。
4. **OAuth client** で **Register automatically** を選びます。Claude が別の選択肢をあらかじめ選び、**Detected** と表示していることがあります。それが **Register automatically** でなければ、変更してください。**Request headers** は空のままにします。
5. **Add**、**Connect** の順にクリックします。

6. ブラウザーのタブで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

**Register automatically** を選ぶ理由：DeskUse が提供するのは Dynamic Client Registration です。**Use Claude's published identity** が前提とする Client ID Metadata Documents には対応していません。そのため、この選択肢ではサインインが失敗すると予想されます。これはサーバーのコードから導いた内容で、エンドツーエンドでは実行していません。

Claude の設定画面では、コネクターを追加したあとで認証方法を変更できません。変更するには、コネクターを削除して追加し直してください。

Free プランで追加できるカスタムコネクターは 1 つです。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Claude は `deskuse` ツールを呼び出し、画面の観測かウィンドウの一覧表示のアクションを実行して、結果を説明するはずです。ツールの呼び出しの前に Claude が承認を求めますが、この確認を表示しているのは DeskUse ではなく Claude です。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します（リモートのサーバーの場合は、`--full-tools` を付けて起動します）。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。リモートのサーバーには、再開の操作があるコンソールとトレイがあります。
- サーバーが観測した内容は、スクリーンショットも含めて Claude とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

### Claude に内蔵の Computer Use とは別物です

Claude Desktop には、独自の Computer Use（AI にパソコンを操作させる機能）があります。DeskUse はそれとは別の MCP サーバーで、複数のクライアントで使え、同じツールの中にシェル、ファイル、文書のツールも備え、リモートからも接続できます。それぞれにできることは、[内蔵の Computer Use と MCP サーバーの比較](../compare/built-in-computer-use.md)をご覧ください。DeskUse は、Anthropic とは提携・関係のない独立したプロジェクトです。

### デスクトップ拡張機能（`.mcpb`）

Claude Desktop では、**Settings > Desktop app > Extensions** から `.mcpb` ファイルのローカルサーバーをインストールできます。DeskUse の各リリースでは、バンドル `deskuse-v<version>-win64.mcpb` もビルドされ、リリースアセットとして公開されます。このバンドルはサーバーを stdio モードで実行し、コード署名されていません。また、Claude Desktop へのインストールは未検証です。手順として文書化しているのは、上の設定ファイルを使う方法です。

## うまくいかないとき

### Claude Desktop にサーバーが表示されない

1. Claude Desktop を完全に終了し、もう一度起動します。
2. ファイルが正しい JSON で、パスのバックスラッシュがすべて 2 つ重ねになっているかを確認します。
3. パスが絶対パスで、`deskuse.exe` を指しているかを確認します。
4. `%APPDATA%\Claude\logs` にある `mcp.log` と `mcp-server-deskuse.log` を読みます。
5. コマンドを自分で実行して、エラー出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。
6. MSIX でインストールした場合は、上の注意欄をご覧ください。

### `unknown or unregistered client_id`

ブラウザーには認可ページではなく、DeskUse の「この接続リクエストは受け付けられませんでした」というページが開き、「サーバーからのメッセージ」の下にこのテキストが表示されます。これは、クライアントが Dynamic Client Registration で登録していないことを意味します。たとえば **Use Claude's published identity** を選んだ場合です。コネクターを削除し、**Register automatically** を選んで追加し直してください。

### コネクターからサーバーに到達できない

Claude は Anthropic のクラウドから接続するため、`localhost`、`127.0.0.1`、LAN 内のアドレスでは接続できません。モバイルデータ通信につないだスマートフォンで `https://<name>.<tailnet>.ts.net/health` を開いてみてください。応答がなければ、トンネルの準備ができていません。[リモートアクセス](../guides/remote-access.md)をご覧ください。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [Claude Code](./claude-code.md) · [Gemini アプリ](./gemini-app.md) · [リモート認証](../concepts/remote-auth.md)
