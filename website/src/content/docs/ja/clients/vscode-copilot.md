---
title: "VS Code と GitHub Copilot：Windows を操作する MCP サーバーの設定"
description: "mcp-config.json か .vscode/mcp.json で VS Code の GitHub Copilot に DeskUse を設定（stdio または HTTPS）。"
sidebar:
  label: VS Code と GitHub Copilot
  order: 40
---

VS Code の GitHub Copilot に、Windows 向けの Computer Use（AI にパソコンを操作させること）を行う MCP サーバーを追加するには、`C:\Tools\deskuse\deskuse.exe connect vscode` を実行し、VS Code を再起動します。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。VS Code の GitHub Copilot と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「高」。ベンダーのドキュメントに基づいています。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03（ベンダーのリファレンスページの日付は 2026-12-02）
- **ベンダーのドキュメント：** [MCP configuration reference](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)、[Add and manage MCP servers](https://code.visualstudio.com/docs/copilot/customization/mcp-servers)
:::

現在の VS Code には、MCP サーバーを設定する場所が 2 つあります。**Copilot harness** は、`mcpServers` キーを持つ `~/.copilot/mcp-config.json` を読み込みます。使うのはこちらです。古い **Local harness** は、`servers` キーを持つ `.vscode/mcp.json` とプロファイルの `mcp.json` を読み込みます。Microsoft はこちらを非推奨とし、2027 年 2 月に削除する予定です。

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、VS Code を再起動します。

```powershell
C:\Tools\deskuse\deskuse.exe connect vscode
```

[ファイルを直接編集する](#by-editing-the-file)に示すエントリーが、Copilot harness のファイルである `~/.copilot/mcp-config.json` に追加されます。ファイルのほかの部分は変わりません。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

続く節では、手動で設定する方法を説明します。どれか 1 つを行えば十分です。

### ガイド付きの設定を使う

1. コマンドパレット（<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>）を開き、**MCP: Add Server** を実行します。
2. **Command (stdio)** を選び、コマンド `C:\Tools\deskuse\deskuse.exe serve --stdio` を入力します。
3. サーバー ID に `deskuse` と入力します。
4. スコープに **Global**、保存先に **Copilot Global** を選びます。

**Chat: Open Customizations** から始めることもできます。Copilot harness を選んで **MCP Servers** を開き、**Add Server**（**User** グループにあるプラスのボタン）を使います。

### ファイルを直接編集する

`~/.copilot/mcp-config.json`、つまり `%USERPROFILE%\.copilot\mcp-config.json` を開くか、作成します（環境変数 `COPILOT_HOME` を設定している場合は、それが指すフォルダーにある `mcp-config.json`）。`mcpServers` の中にエントリーを追加します。

```json title="%USERPROFILE%\\.copilot\mcp-config.json"
{
  "mcpServers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"],
      "tools": ["*"]
    }
  }
}
```

`"tools": ["*"]` を指定すると、サーバーが一覧に出すツールがすべて公開されます。既定では、統合ツール `deskuse` 1 つです。

### ワークスペースのファイル（試験的）

ワークスペースのルートに置く `.mcp.json` ファイルも、同じ `mcpServers` の形式を使います。VS Code はこれを試験的な機能としており、ガイド付きの設定でこのファイルが選択肢に出るのは、設定 `chat.mcp.workspaceRootConfig.enabled` がオンのときだけです。

### 旧形式の `.vscode/mcp.json`

Local harness をまだ使っている場合、このファイルは `servers` キーを使います。

```json title=".vscode/mcp.json"
{
  "servers": {
    "deskuse": {
      "type": "stdio",
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

Copilot harness はこのファイルを直接は読みませんが、VS Code は、このファイルのうち条件を満たすエントリーを Copilot harness に引き渡すことができます。`code --add-mcp` も、この旧形式で書き込みます。新しく設定する場合は `mcp-config.json` を使ってください。

## リモート接続の設定（HTTPS + OAuth）

これが必要なのは、VS Code から別のパソコン上の DeskUse に接続する場合だけです。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. HTTP のエントリーを追加します。ガイド付きの設定では **HTTP (HTTP or Server-Sent Events)** を選び、URL を入力します。ファイルに書く場合は次のとおりです。

   ```json title="%USERPROFILE%\\.copilot\mcp-config.json"
   {
     "mcpServers": {
       "deskuse": {
         "type": "http",
         "url": "https://<name>.<tailnet>.ts.net/mcp"
       }
     }
   }
   ```

3. VS Code に **Authenticate** の操作が表示されたら、それを実行します。ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

未確認：VS Code のリファレンスページには、VS Code が Dynamic Client Registration（DeskUse が提供している方式）を使うかどうかが書かれていません。サインインに失敗する場合、現時点でサポートしている方法は上の stdio の設定です。`oauthClientId` フィールドは、事前に登録したクライアントを使うサーバー向けのもので、ここでは必要ありません。

## 最初に試す安全なプロンプト

Copilot Chat で、まずは画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

VS Code は、サーバーを起動する前にそのサーバーを信頼するかどうかを尋ねたり、ツールの呼び出しに承認を求めたりすることがあります。これらの確認を表示しているのは DeskUse ではなく VS Code です。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Copilot とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

## うまくいかないとき

### サーバーが起動しない

1. **MCP: List Servers** を実行し、`deskuse` の操作を開きます。無効になっているサーバーは起動しません。
2. パスのバックスラッシュがすべて 2 つ重ねになっていて、パスが絶対パスであることを確認します。
3. コマンドを自分で実行して、エラー出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。

### `.vscode/mcp.json` にサーバーがあるのに Copilot が使わない

`.vscode/mcp.json` は、非推奨になった Local harness のファイルです。エントリーを `~/.copilot/mcp-config.json` に移し、キーを `servers` から `mcpServers` に変え、上の例のように `"tools": ["*"]` を追加してください。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [Cursor](./cursor.md) · [Cline](./cline.md) · [クイックスタート](../start/quickstart.md)
