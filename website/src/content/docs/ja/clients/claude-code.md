---
title: "Claude Code で Windows パソコンを操作する：MCP サーバーの追加と設定"
description: "コマンド 1 つで Claude Code の MCP 設定に DeskUse を追加し、画面、マウス、キーボード、シェル、ファイルを通じて Windows アプリを操作させます。"
sidebar:
  label: Claude Code
  order: 10
---

Claude Code から Windows デスクトップを操作できるようにするには、`C:\Tools\deskuse\deskuse.exe connect claude-code` を 1 回実行します。以後、Claude Code は必要なときに DeskUse を起動します。DeskUse は、Windows 向けの Computer Use（AI にパソコンを操作させること）を提供する MCP サーバーです。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Claude Code と DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は「高」。ベンダーのドキュメントに基づいています。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Connect Claude Code to tools via MCP](https://code.claude.com/docs/en/mcp)
:::

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、Claude Code を再起動します。

```powershell
C:\Tools\deskuse\deskuse.exe connect claude-code
```

このコマンドは、Claude Code 自身のコマンド（下の手順 1 と同じもの）を、すべてのプロジェクトを対象に実行します。そのあと Claude Code で `/mcp` と入力すると、`deskuse` が接続済みとして表示されるはずです。変更される内容と元に戻す方法は、[`connect`](../reference/cli.md#connect) をご覧ください。

### 手動で設定する

1. コマンドプロンプト（`cmd`）で次を実行します。

   ```cmd
   claude mcp add --transport stdio --scope user deskuse -- "C:\Tools\deskuse\deskuse.exe" serve --stdio
   ```

   `--` より前はすべて Claude Code 自身のオプションです。`--` より後ろはすべて Claude Code が実行するコマンドで、手を加えずにそのまま渡されます。`--` がないと、Claude Code は `--stdio` を自分のオプションとして解釈しようとします。

   `--scope user` を付けると、サーバーはすべてのプロジェクトで使えるようになり、`~/.claude.json` に保存されます。これを省くと（スコープ `local`）、現在のプロジェクトだけに追加されます。`--scope project` を使うと、プロジェクトの `.mcp.json` に書き込まれ、そのプロジェクトを使う全員が利用できます。

2. 保存された内容を確認します。

   ```cmd
   claude mcp get deskuse
   ```

   コマンドが `deskuse.exe` のフルパスで、引数が `serve --stdio` になっている必要があります。違っていた場合は、`claude mcp remove deskuse` でエントリーを削除し、代わりに[プロジェクトファイル](#project-file-instead-of-a-command)を使ってください。プロジェクトファイルなら、シェルが `--` をどう渡すかに左右されません。

3. Claude Code を起動し（`claude`）、`/mcp` と入力します。`deskuse` が接続済みとして表示されるはずです。

### コマンドの代わりにプロジェクトファイルを使う

設定をプロジェクトで共有するには、プロジェクトのルートにある `.mcp.json` に次の内容を書きます。

```json title=".mcp.json"
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

パスはお使いのパソコン固有のものなので、このファイルを使う全員が、同じフォルダーにプログラムを置く必要があります。プロジェクトファイルにあるサーバーを起動する前に、Claude Code はあなたに承認を求めます。

## リモート接続の設定（HTTPS + OAuth）

これが必要なのは、Claude Code から別のパソコン上の DeskUse に接続する場合だけです。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. URL を追加します。

   ```powershell
   claude mcp add --transport http deskuse https://<name>.<tailnet>.ts.net/mcp
   ```

   URL は自分の MCP URL に置き換えてください。

3. サインインします。Claude Code のセッションで `/mcp` と入力してサーバーを選ぶか、シェルから `claude mcp login deskuse` を実行します。

4. ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

Claude Code はサーバーに自動で自身を登録し（Dynamic Client Registration）、`http://localhost:<port>/callback` 形式のコールバックを使います。サーバーはループバックアドレスへの `http://` のコールバックを受け付けるため、追加の設定は不要です。これはサーバーのコードから導いた内容で、エンドツーエンドでは実行していません。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Claude は `deskuse` ツールを呼び出し、画面の観測かウィンドウの一覧表示のアクションを実行して、結果を説明するはずです。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、`--stdio` の後ろに `--full-tools` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Claude Code とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

### この用途で関係する Claude Code の制限

- **出力サイズ。** Claude Code は、MCP ツールの出力を既定で 25,000 トークンまでに制限しています（`MAX_MCP_OUTPUT_TOKENS`）。画像を含む結果も、この上限の対象です。観測のたびに、また既定ではクリック、入力、キー操作のたびにスクリーンショットが返されるため、`capture.max_image_edge` は既定値のままにしてください。[設定リファレンス](../reference/config.md)をご覧ください。
- **起動のタイムアウト。** `MCP_TIMEOUT` は、Claude Code がサーバーの起動を待つ時間をミリ秒で指定します（`MCP_TIMEOUT=10000` で 10 秒）。
- **ツールのタイムアウト。** `MCP_TOOL_TIMEOUT` は、すべてのツール呼び出しの制限時間を指定します（未設定の場合は約 28 時間）。`.mcp.json` のサーバーのエントリーにミリ秒単位の `"timeout"` 値を書くと、そのサーバーについてはこちらが優先されます。
- **リモートの応答**は、16 MiB を超えると失敗します。
- `claude mcp add-from-claude-desktop` は macOS と WSL でしか動かないため、ネイティブの Windows 版 Claude Desktop の設定はコピーできません。

## うまくいかないとき

### `Failed to connect`

`claude mcp list` にこの状態が表示され、続けて理由が示されます。サーバー自身のエラー出力を見るには、同じコマンドをターミナルで自分で実行します。

```powershell
C:\Tools\deskuse\deskuse.exe serve --stdio
```

プログラムが起動すると、ログを何行か出力してから入力待ちになります。<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了してください。起動しない場合は、表示されるメッセージに理由が示されます。

### `spawn … ENOENT`

たいていは、Claude Code が試したパスにプログラムが見つからなかったことを意味します（`ENOENT` は「そのようなファイルやディレクトリはない」という意味です。Claude Code のドキュメントでは、関連する設定で実行ファイルのパスを誤った例として `spawn claude ENOENT` が示されています）。`claude mcp get deskuse` でパスを確認してください。パスは絶対パスで、フォルダーではなく `deskuse.exe` そのものを指している必要があります。プログラムを移動した場合は、新しいフォルダーの `deskuse.exe` で `connect claude-code` をもう一度実行してください。

### Claude が `USER_CONTROL` または `EMERGENCY_STOPPED` で止まる

Claude がクリックや入力をしている最中にマウスやキーボードに触れたか、緊急停止のショートカットキーを押したためです。画面上部のステータス表示で**再開**を押してください。あなたの入力が原因の場合は、入力が 10 秒間なければ、制御は自動的にも戻ります。呼び出しはそれを待ってから `CONTROL_RETURNED` で終わり、Claude は画面を見直します。ステータス表示をオフにしている場合や、`--no-guards` を付けてサーバーを起動した場合は、サーバーを再起動します。`/mcp` と入力して `deskuse` に再接続するか、Claude Code を再起動してください。ただし、ほかにも動いている DeskUse があり、同じ緊急停止で止まっている場合、再起動しても緊急停止は解除されません。[stdio モードの制限](./index.md#limits-of-stdio-mode)をご覧ください。

### 1 つのアクションだけを止める

<kbd>Esc</kbd> を押すと、実行中の呼び出しが取り消されます。DeskUse はすぐにアクションを終わらせ、押しているキーとボタンをすべて離します。すでに行われたクリックや入力は元に戻りません。[呼び出しの取り消し](../concepts/human-control.md#taking-a-call-back)をご覧ください。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [Claude Desktop と claude.ai](./claude-desktop.md) · [Codex](./codex.md) · [クイックスタート](../start/quickstart.md)
