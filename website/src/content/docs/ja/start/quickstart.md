---
title: "クイックスタート：Windows で MCP サーバーを設定する"
description: "Windows で MCP サーバーを設定する手順。DeskUse を入手し、doctor で確認して Claude Code、Cursor、Codex に追加。トンネル・アカウント不要。"
sidebar:
  label: "クイックスタート"
  order: 20
---

Claude Code、Cursor、Codex などのローカルの AI クライアントに Windows パソコンを操作させるには、DeskUse をフォルダーに展開し、`deskuse.exe doctor` でパソコンを確認してから、`deskuse.exe serve --stdio` を実行するエントリーをクライアントの MCP 設定に 1 つ追加します。

このページでは、ローカル（stdio）接続を設定します。クライアントが自分でサーバーを起動するため、アカウントもトンネルも、ポートの開放も必要ありません。Gemini アプリなどのクラウド上のアプリから使う場合は、[リモートアクセス](../guides/remote-access.md)をご覧ください。

## 始める前に

- Windows パソコン。DeskUse は Windows 11 上で開発されています。Windows 10 は未検証です。
- このパソコンで動く MCP クライアント（Claude Code、Cursor、Codex など）。
- ダウンロードについて：プログラムはコード署名されていないため、初回の実行時に「Windows によって PC が保護されました」と表示されることがあります。[未署名のバイナリを実行する](../help/smartscreen.md)を参照してください。
- 試しても困らないパソコンを使ってください。既定では、AI は高リスクの操作を確認なしで実行できます（[何が起きたのか](#what-just-happened)を参照）。

## 1. ダウンロードして展開する

1. [Releases ページ](https://github.com/huuufu/deskuse/releases)を開き、最新のリリースから Windows 用の zip（`DeskUse-v<version>-win64-universal.zip`）と `SHA256SUMS` をダウンロードします。Releases ページが空の場合は、最初のリリースがまだ公開されていません。代わりに[ソースからビルド](../guides/build-from-source.md)してください。
2. zip を `SHA256SUMS` と照合して検証します。手順は[インストール：ダウンロードを検証する](./install.md#verify-the-download)にあります。
3. 通常のフォルダー（たとえば `C:\Tools\deskuse`）に展開します。ファイルはすべて同じ場所にまとめておいてください。

`%LOCALAPPDATA%\DeskUse` には展開しないでください。ここはサーバーのデータフォルダーです。シークレットが保存されており、サーバーは AI がこのフォルダーで作業することをブロックします。

このページでは以降、`C:\Tools\deskuse\deskuse.exe` を使います。別のフォルダーを選んだ場合は、パスを読み替えてください。

## 2. パソコンを確認する

PowerShell を開いて、次を実行します。

```powershell
C:\Tools\deskuse\deskuse.exe doctor
```

`doctor` は JSON のレポートを 1 つ出力するだけで、何も変更しません。短くした例：

```json
{
  "autonomous_mode": true,
  "compact_tool_mode": true,
  "elevated_admin": false,
  "monitors": [
    { "index": 0, "is_primary": true, "rect": { "bottom": 1080, "left": 0, "right": 1920, "top": 0 }, "scale_factor": 1.0 }
  ],
  "monitors_count": 1,
  "version": "2.2.0",
  "visible_windows_count": 12,
  "winrt_ocr_available": true
}
```

次の項目を確認します。

| 項目 | 確認すること |
|---|---|
| `monitors` / `monitors_count` | 画面が検出されていること。`monitors` の各エントリーには、画面の位置とサイズ（`rect`）、拡大率が表示されます。 |
| `winrt_ocr_available` | `true` なら、UI Automation で取得できないテキストに Windows OCR を使えます。読み取れるのは、お使いの Windows ユーザーにインストールされている言語だけです。 |
| `elevated_admin` | `true` は、管理者として実行したことを示します。その場合、AI が実行するものもすべて管理者権限で動きます。昇格していない通常のセッションのほうが安全です。 |
| `autonomous_mode` | 既定値は `true` で、承認プロンプトは無効です。 |

レポートには Tailscale、`cloudflared`、Chrome の項目もあります。これらが関係するのはリモートアクセスと Chrome ツールだけなので、今は気にしなくてかまいません。すべての項目は[コマンドラインリファレンス](../reference/cli.md)に載っています。

## 3. stdio でクライアントを接続する

以下から、お使いのクライアントを選んでください。どの設定例も `serve --stdio` でサーバーを起動します。設定例は各ベンダーのドキュメントに記載された形式に従っていますが、エンドツーエンドではまだ検証していません。詳細、そのほかのクライアント、既知の問題は、リンク先のクライアント別のページにあります。

### Claude Code

コマンド プロンプト（`cmd`）で次を実行します。

```cmd
claude mcp add --transport stdio --scope user deskuse -- "C:\Tools\deskuse\deskuse.exe" serve --stdio
```

`--` で Claude Code 自身のオプションが終わるため、`--stdio` はサーバーに渡されます。保存された内容は `claude mcp get deskuse` で確認できます。コマンドは `deskuse.exe` のフルパス、引数は `serve --stdio` になっている必要があります。違っている場合は、`claude mcp remove deskuse` でエントリーを削除し、代わりに[プロジェクトファイル](../clients/claude-code.md#project-file-instead-of-a-command)を使ってください。詳しくは [Claude Code](../clients/claude-code.md) をご覧ください。

### Cursor

`~/.cursor/mcp.json`（すべてのプロジェクト）または `.cursor/mcp.json`（1 つのプロジェクト）に、次のエントリーを追加します。

```json title="~/.cursor/mcp.json"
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

JSON では、バックスラッシュを 2 つ重ねて書く必要があります。詳しくは [Cursor](../clients/cursor.md) をご覧ください。

### Codex

`~/.codex/config.toml` に次を追加します。

```toml title="~/.codex/config.toml"
[mcp_servers.deskuse]
command = 'C:\Tools\deskuse\deskuse.exe'
args = ["serve", "--stdio"]
tool_timeout_sec = 120
```

TOML では、単一引用符で囲むと Windows のパスが書いたとおりに扱われます。詳しくは [Codex](../clients/codex.md) をご覧ください。

### そのほかのクライアント

ローカルのプログラムを起動できる MCP クライアントなら、同じコマンドと引数で使えます。VS Code、Gemini CLI、Antigravity、Cline などについては、[AI クライアントの接続](../clients/index.md)を参照してください。

## 4. 安全な最初のタスクを試す

1. クライアントを再起動または再読み込みして、サーバーを起動させます。
2. 次のように頼みます。

   ```text wrap
   List my open windows and describe the screen. Do not click anything.
   ```

   モデルが画面を観測して答えます。クリックも入力も行われません。
3. 次に、小さな操作を試します。

   ```text wrap
   Open Notepad and type "Hello from my AI client".
   ```

   操作中は、画面上部のステータス表示に、いま行っていることが表示されます。途中でマウスやキーボードに触れると、AI は操作を中断し、あなたの入力が 10 秒間なければ続きに戻ります。

[最初のタスク](./first-task.md)では、名前や番号によるコントロールの操作、入力、コマンドの実行、AI の止め方を順に説明しています。

## 何が起きたのか

- **クライアントに見えたツールは `deskuse` の 1 つだけです。** すべての操作はこのツールを通ります。`--full-tools` を付けてサーバーを起動すると、代わりに 41 個のツール（`deskuse` と 40 個の個別ツール）が一覧表示されます。
- **スクリーンショットが AI クライアントに送られました。** 観測のたびに、またクリック、入力などの画面操作の結果にも画面の画像が含まれ、クライアントとそのモデル提供元に送られます。パスワードマネージャーのウィンドウは、どの画像でも黒塗りになります。パスワード欄は、観測と、ほとんどの場合は操作後のスクリーンショットでも黒塗りになります（操作の直後に現れたサインイン画面は、その 1 枚の画像に黒塗りされずに写ることがあります）。それ以外に見えているものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)を参照してください。
- **承認は既定で無効です。** 「削除」ボタンのクリックや `Remove-Item` の実行など、ポリシーが高リスクと判定する操作は、確認なしで実行されます。`--strict-approvals` でプロンプトを有効にできますが、stdio モードでは応答できません（下記を参照）。既定の動作の全体は[セキュリティモデル](../concepts/security-model.md)にあります。
- **<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> で止まります。** 緊急停止中は、状態確認を除くすべてのツール呼び出しが拒否され、AI が開始したシェルセッションは終了します。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。

:::caution[stdio モードの制限]
stdio モードには、コンソールもトレイアイコンもありません。そのため、次の制限があります。

- **再開できる場所はステータス表示だけです。** 緊急停止の後は、画面上部のステータス表示で**再開**を押します。ステータス表示をオフにしている場合や、`--no-guards` を付けてサーバーを起動している場合は、代わりにクライアントを再起動してください。サーバーも起動し直されます。
- **承認プロンプトは表示されません。** `--strict-approvals` を付けると、高リスクの操作はすべて 60 秒待ったあと `APPROVAL_TIMEOUT` で失敗します。
- **ショートカットキーを別のインスタンスが使っている場合があります。** DeskUse がすでにトレイで動いている場合、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> はそのインスタンスが登録しているため、押して止まるのはトレイ側で、クライアントが起動したほうではありません。クライアント側でこのショートカットキーを使いたい場合は、先にトレイ側を終了してください。

制限の一覧は [AI クライアントの接続](../clients/index.md)にあります。
:::

## 次のステップ

- [リモートアクセス](../guides/remote-access.md)：Gemini アプリなどのクラウド上のアプリから、このパソコンに接続します。
- [厳格承認モード](../guides/strict-approvals.md)：高リスクの操作をダイアログで確認します（HTTP モード）。
- [セキュリティモデル](../concepts/security-model.md)：AI が確認なしで実行できること。
- [インストール](./install.md)：zip の中身、ファイルの置き場所、サーバーのそのほかの起動方法。
