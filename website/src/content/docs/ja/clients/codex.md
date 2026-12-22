---
title: "Codex CLI と ChatGPT デスクトップの MCP 設定：Windows で Computer Use を使う"
description: "codex mcp add か config.toml で Codex CLI に DeskUse を追加します。ChatGPT デスクトップアプリと IDE 拡張機能も同じ設定です。"
sidebar:
  label: Codex と ChatGPT デスクトップ
  order: 50
---

Codex で Windows 向けの MCP による Computer Use（AI にパソコンを操作させること）を使うには、`C:\Tools\deskuse\deskuse.exe connect codex` を実行し、Codex を再起動します。

:::note[状態：導出・未検証]
- **検証状況：** ドキュメントとコードからの導出、未検証。Codex CLI や ChatGPT デスクトップアプリと DeskUse を組み合わせたエンドツーエンドの実行は、まだ誰も行っていません。
- **設定形式：** 確度は Codex CLI が「高」、ChatGPT デスクトップアプリが「中」。ベンダーのドキュメントに基づいています。例に出てくる `.exe` のパスはこのプロジェクトが用意したもので、ベンダーのどのページにも載っていません。
- **最終確認日：** 2026-12-03
- **ベンダーのドキュメント：** [Model Context Protocol (Codex)](https://learn.chatgpt.com/docs/extend/mcp?surface=cli)
:::

ベンダーによると、同じマシン上の ChatGPT デスクトップアプリ、Codex CLI、Codex の IDE 拡張機能は 1 つの MCP 設定を共有するため、どれか 1 つで追加したサーバーはほかでも表示されます。ウェブ版の ChatGPT は、この設定を読みません。

## 始める前に

1. リリースを、`C:\Tools\deskuse` のような通常のフォルダーに展開します。データフォルダー `%LOCALAPPDATA%\DeskUse` には展開しないでください。[インストール](../start/install.md)をご覧ください。
2. ターミナルを開き、組み込みのチェックを実行します。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを出力するだけで、何も変更しません。`winrt_ocr_available` が `true` で、`monitors` にお使いの画面が並んでいれば問題ありません。このプログラムはコード署名されていないため、初回の実行時に Windows が警告を表示することがあります。[Windows によって PC が保護されました](../help/smartscreen.md)をご覧ください。

## ローカル接続の設定（stdio）

次のコマンドを実行してから、Codex を再起動します。

```powershell
C:\Tools\deskuse\deskuse.exe connect codex
```

[下に示すテーブル](#by-editing-configtoml)が `config.toml` に追加されます。ファイルのほかの部分は変わりません。そのあと Codex で `/mcp` と入力すると、有効なサーバーが表示されます。ChatGPT デスクトップアプリと IDE 拡張機能も、同じファイルを読み込みます。コマンドの詳細は [`connect`](../reference/cli.md#connect) をご覧ください。

続く 3 つの節では、手動で設定する方法を説明します。どれか 1 つを行えば十分です。

### `codex mcp add` を使う

1. ターミナルで次を実行します。

   ```powershell
   codex mcp add deskuse -- C:\Tools\deskuse\deskuse.exe serve --stdio
   ```

   `--` より後ろはすべて、Codex が実行するコマンドです。

2. `codex mcp list` を実行して、サーバーが表示されることを確認します。保存された内容を正確に確かめるには、`config.toml` を開きます（次の節）。`command` がフルパスで、`args` が `["serve", "--stdio"]` になっている必要があります。違っていた場合は、次の節のとおりにファイルを修正してください。
3. Codex を起動して `/mcp` と入力すると、有効なサーバーが表示されます。

### `config.toml` を編集する

Codex は MCP サーバーを `~/.codex/config.toml`（ユーザープロファイル内の `.codex` フォルダー）から読み込みます。プロジェクトに専用の `.codex/config.toml` を置くこともでき、Codex はこれを信頼済みのプロジェクトでだけ読み込みます。IDE 拡張機能では、MCP サーバーを歯車メニューから管理します。

```toml title="~/.codex/config.toml"
[mcp_servers.deskuse]
command = 'C:\Tools\deskuse\deskuse.exe'
args = ["serve", "--stdio"]
tool_timeout_sec = 120
```

- パスは一重引用符で囲みます。TOML では、一重引用符の中のバックスラッシュは文字どおりに扱われます。二重引用符で囲む場合は、バックスラッシュをすべて 2 つ重ねる必要があります。
- `tool_timeout_sec` の既定値は 60 秒です。ステップの多い `batch`、長いシェルコマンド、あなたがパソコンを使っている間待つ呼び出しは、これより長くかかることがあるため、120 にして余裕を持たせています。`startup_timeout_sec` の既定値は 10 秒です。
- ツールを 1 つではなく 41 個（`deskuse` と、40 個の個別のツール）公開するには、`args = ["serve", "--stdio", "--full-tools"]` とします。

ベンダーのページには、Windows での `config.toml` のパスは書かれていません。`codex mcp add` を使えば、正しいファイルに書き込まれます。

### ChatGPT デスクトップアプリ

1. **Settings** を開き、**MCP servers** を選びます。
2. **Add server** を選びます。
3. 名前に `deskuse` と入力し、**STDIO** を選んで、コマンド `C:\Tools\deskuse\deskuse.exe serve --stdio` を入力します。引数を別の欄に入れるかどうかは、ベンダーのページからはわかりません。別の欄がある場合は、そこに `serve --stdio` を入れてください。
4. 保存してから、**Restart** を選びます。

入力欄に `/mcp` と入力すると、接続済みのサーバーが表示されます。どのプランでこの機能が使えるのか、また Windows でもすべての手順が同じなのかは、ベンダーのページには書かれていません。

## リモート接続の設定（HTTPS + OAuth）

別のパソコン上の DeskUse に接続するときに使います。同じパソコンなら stdio を使ってください。

1. Windows パソコン側で、公開 HTTPS アドレスを持つ HTTP モードで DeskUse を起動し、MCP URL をコピーします。[リモートアクセス](../guides/remote-access.md)をご覧ください。
2. URL を追加して、サインインします。

   ```powershell
   codex mcp add deskuse --url https://<name>.<tailnet>.ts.net/mcp
   codex mcp login deskuse
   ```

   URL は自分の MCP URL に置き換えてください。

   ChatGPT デスクトップアプリでは、**STDIO** の代わりに **Streamable HTTP** を選び、URL を入力して保存し、再起動します。求められたら **Authenticate** を選びます。

3. ブラウザーで DeskUse の認可ページが開きます。Windows パソコンで確認した 6 桁のペアリングコードを入力します。コードはコンソールの **AI クライアントを接続**欄に表示されます。トレイメニューの**ペアリングコードをコピー**を選んでコピーすることもできます。コードの有効期間は 10 分で、使えるのは 1 回だけです。

Codex は登録方法を自動で選びます（`auto`）。サーバーが対応していれば Client ID Metadata Documents を、そうでなければ Dynamic Client Registration を使います。DeskUse が提供するのは Dynamic Client Registration だけなので、`auto` ではこちらが使われるはずです。強制するには、`codex mcp login deskuse --oauth-client-registration dcr` を実行します。これはベンダーのページとサーバーのコードから導いた内容で、エンドツーエンドでは実行していません。

Codex の既定のコールバックは `http://127.0.0.1/callback` で、サーバーごとのサフィックスが付くこともあります。サーバーはループバックのコールバックを受け付けますが、クライアントが登録したアドレスと、ポートまで含めて完全に一致するかを比較します。リダイレクトのエラーでサインインに失敗する場合は、[うまくいかないとき](#problems)をご覧ください。

ブラウザーのないターミナルでは `codex mcp login deskuse --no-browser` を使い、求められたらリダイレクト先の URL 全体をターミナルに貼り付けます。

## 最初に試す安全なプロンプト

まずは、画面を見るだけの依頼から始めます。

```text wrap
List my open windows and describe what is on the screen. Do not click anything.
```

Codex は `deskuse` ツールを呼び出し、画面の観測かウィンドウの一覧表示のアクションを実行するはずです。次に、結果を確かめられる小さな操作を 1 つ試します。たとえば「メモ帳を開いて、1 行だけ文字を入力して」などです。

## 知っておきたいこと

- クライアントに見えるのは `deskuse` というツール 1 つだけです。代わりに 41 個のツール（`deskuse` と、40 個の個別のツール）を一覧表示するには、引数の `"--stdio"` の後ろに `"--full-tools"` を追加します。[ツールリファレンス](../reference/tools.md)をご覧ください。
- 承認プロンプトは既定で無効です。「削除」ボタンのクリック、ウィンドウを閉じる操作、`Remove-Item` の実行といった高リスクの操作も、確認なしで実行されます。`--strict-approvals` を付けると、高リスクの操作のたびに、その前にパソコン上の Windows ダイアログで確認を求めます。応答がなければ、その操作は 60 秒後に `APPROVAL_TIMEOUT` で失敗します。[厳格承認モード](../guides/strict-approvals.md)をご覧ください。パターン照合による破壊的な操作の一覧に当てはまるものは、常に拒否されます。ただし、これはサンドボックスではありません。[セキュリティモデル](../concepts/security-model.md)をご覧ください。
- AI をすぐに止めるには、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> を押します。このデスクトップで DeskUse を使っているすべてのアプリの AI が止まります。AI に続けさせるには、画面上部のステータス表示で**再開**を押します。[stdio モードの制限](./index.md#limits-of-stdio-mode)をお読みください。
- サーバーが観測した内容は、スクリーンショットも含めて Codex とそのモデル提供元に送られます。パスワードマネージャーのウィンドウは黒塗りされます。パスワード欄は、完全な観測結果では黒塗りされます。アクションのあとに返されるスクリーンショットでも、UI Automation（UI オートメーション）の応答が間に合えば黒塗りされます（アクションの直後に現れたサインイン画面は、そのフレームでは黒塗りされずに送られることがあります）。画面に見えているそれ以外のものは、そのまま送られます。[パソコンから送信されるもの](../concepts/privacy.md)をご覧ください。

### Codex に内蔵の Computer Use とは別物です

Codex アプリには、独自の Computer Use 機能があります。DeskUse はそれとは別の MCP サーバーで、複数のクライアントで使え、同じツールの中にシェル、ファイル、文書のツールも備え、リモートからも接続できます。[内蔵の Computer Use と MCP サーバーの比較](../compare/built-in-computer-use.md)をご覧ください。DeskUse は、OpenAI とは提携・関係のない独立したプロジェクトです。

## うまくいかないとき

### `codex mcp list` にサーバーは表示されるが、ツールがまったく現れない

1. `config.toml` のパスを確認します。絶対パスで、一重引用符で囲まれ、`deskuse.exe` を指している必要があります。
2. コマンドを自分で実行して、エラー出力を確認します：`C:\Tools\deskuse\deskuse.exe serve --stdio`（<kbd>Ctrl</kbd>+<kbd>C</kbd> で終了します）。
3. お使いのパソコンでサーバーの起動に時間がかかる場合は、`startup_timeout_sec` を増やします。

### ツールの呼び出しがタイムアウトする

`deskuse` の `tool_timeout_sec` を増やします。マウスに触れたり緊急停止を押したりしたあとで、すべての呼び出しが失敗するようになった場合は、サーバーが一時停止しています。画面上部のステータス表示で**再開**を押してください。[stdio モードの制限](./index.md#limits-of-stdio-mode)をご覧ください。

### `redirect_uri does not exactly match any registered URI for this client`

ブラウザーには認可ページではなく、DeskUse の「この接続リクエストは受け付けられませんでした」というページが開き、「サーバーからのメッセージ」の下にこのテキストが表示されます。これは、Codex が送ったコールバックのアドレスが、登録時のアドレスと異なる場合（たとえばポートだけが違う場合）に起こります。`config.toml` の `mcp_oauth_callback_port` でポートを固定し（Codex の文書化された設定ですが、このサーバーでの効果は未検証です）、もう一度 `codex mcp login deskuse` を実行します。

### `unknown or unregistered client_id`

ブラウザーには認可ページではなく、DeskUse の「この接続リクエストは受け付けられませんでした」というページが開き、「サーバーからのメッセージ」の下にこのテキストが表示されます。Codex が登録をせずにサインインしようとしました。`codex mcp login deskuse --oauth-client-registration dcr` を実行してください。

## 結果を報告する

試した方は、うまくいったかどうかにかかわらず、[結果を報告](./index.md#report-your-result)してください。

関連：[すべてのクライアント](./index.md) · [Claude Code](./claude-code.md) · [Gemini CLI](./gemini-cli.md) · [クイックスタート](../start/quickstart.md)
