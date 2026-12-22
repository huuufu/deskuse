---
title: "Cursor の MCP 設定：Windows デスクトップを操作する"
description: "Cursor の mcp.json に DeskUse を追加し、エージェントが Windows アプリを見て操作できるようにします。ローカル（stdio）とリモート（HTTPS）の設定。"
sidebar:
  label: Cursor（Grok Build）
  order: 30
---

Cursor に Windows アプリを操作させるには、`C:\Tools\deskuse\deskuse.exe connect cursor` を実行し、Cursor を再起動します。

:::caution[Cursor のドキュメントは現在「Grok Build」になっています]
Cursor の MCP のドキュメントは現在 `docs.grok.com` にリダイレクトされ、製品は「Grok Build」と呼ばれています。設定ファイルは引き続き `.cursor` フォルダーと `mcp.json` という名前を使います。製品名、メニュー、パスは今後も変わる可能性があります。内容が合わないときは、下のベンダーのページを確認してください。
:::

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Cursor（Grok Build）と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「中」。ベンダーのドキュメントに基づいていますが、製品名の変更が進んでいます。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Grok Build: MCP](https://docs.grok.com/build/agents-window/mcp)
:::

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、Cursor を再起動します。

```powershell
C:\Tools\deskuse\deskuse.exe connect cursor
```

下に示すエントリーが、すべてのプロジェクトで使われる `~/.cursor/mcp.json` に追加されます。ファイルのほかの部分は変わりません。そのあとサイドバーの **Customize** を開き、`deskuse` のトグルがオンになっていることを確認します。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

### 手動で設定する

1. 設定ファイルを開くか、作成します。
   - すべてのプロジェクト用：`~/.cursor/mcp.json`、つまり `%USERPROFILE%\.cursor\mcp.json`
   - 1 つのプロジェクト用：プロジェクトフォルダー内の `.cursor\mcp.json`
2. `deskuse` のエントリーを追加します。ファイルにすでに `mcpServers` オブジェクトがある場合は、その中に追加します。

   ```json title="%USERPROFILE%\\.cursor\mcp.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "stdio",
         "command": "C:\\Tools\\deskuse\\deskuse.exe",
         "args": ["serve", "--stdio"]
       }
     }
   }
   ```

   ベンダーのフィールド一覧では `"type": "stdio"` が必須とされているので、省かないでください。`command` は `PATH` 上にあるか、フルパスである必要があります。

3. サイドバーの **Customize** を開き、`deskuse` を探して、トグルがオンになっていることを確認します。無効になっているサーバーは読み込まれません。

クラウドエージェントは `~/.cursor/mcp.json` を読みません。この設定は、あなたのパソコン上のエディターとターミナルアプリ向けです。

DeskUse には、ワンクリックでインストールできるリンクはありません。そのようなリンクにはプログラムの絶対パスを含める必要があり、絶対パスはパソコンごとに異なるためです。`connect` を使えば、正しいパスが書き込まれます。

## リモート接続の設定（HTTPS + OAuth）

これが必要なのは、Cursor から別のパソコン上の DeskUse に接続する場合だけです。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. リモート用のエントリーを追加します。

   ```json title="%USERPROFILE%\\.cursor\mcp.json"
   {
     "mcpServers": {
       "deskuse": {
         "url": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. Cursor がサインインを始めると、ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

Cursor は Dynamic Client Registration でパブリッククライアントとして自身を登録し、PKCE を使います。デスクトップ版のコールバックは `http://localhost:8787/callback` で、サーバーはループバックアドレスへの `http://` のコールバックを受け付けます。これはベンダーのページとサーバーのコードから導いた内容で、エンドツーエンドでは実行していません。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Cursor は既定で、MCP ツールを使う前に承認を求めます。エージェントは `deskuse` ツールを呼び出し、画面の観測かウィンドウの一覧表示のアクションを実行するはずです。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Cursor とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。
- Cursor は、ツールの結果に含まれる画像をチャットに添付します。モデルがその画像を見るかどうかは、選んだモデルによって異なります。

## うまくいかないとき

### ログの確認場所

<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>U</kbd> で出力（Output）パネルを開き、ドロップダウンから **MCP Logs** を選びます。サーバーの起動、各ツールの呼び出し、エラーが表示されます。

### Cursor の MCP タイムアウト、またはツール呼び出しの「failed」

ベンダーは、MCP の呼び出しのタイムアウト値も、その設定項目も文書化していません。次の順に確認してください。

1. **サーバーが起動していない。** **MCP Logs** を読みます。コマンドを自分で実行して出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。よくある原因は、パスの誤りか、`mcp.json` のバックスラッシュが 1 つしかないことです。
2. **アクションが待っていた。** 長いシェルコマンドや長い `wait` は、しばらく実行が続くことがあります。もっと短いステップに分けるよう、エージェントに頼んでください。
3. **AI が停止された。** 緊急停止のあとは、画面上部のステータス表示で**再開**を押すまで、すべてのアクションが拒否されます。アクションの最中にマウスやキーボードを使ったあとは、入力が 10 秒間なければ、制御は自動的にも戻ります。[stdio モードの制限](./index.md#limits-of-stdio-mode)をご覧ください。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [VS Code と GitHub Copilot](./vscode-copilot.md) · [Claude Code](./claude-code.md) · [クイックスタート](../start/quickstart.md)
