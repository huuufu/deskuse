---
title: "アンインストールしてデータをすべて削除する"
description: "DeskUse を完全にアンインストールする手順。停止、自動起動の解除、プログラムとデータフォルダーの削除、Tailscale ノードとクライアントのトークンの削除まで。"
sidebar:
  order: 50
---

DeskUse を完全に削除するには、AI クライアントから外し、サーバーを止めて `deskuse.exe autostart --disable` を実行し、プログラムフォルダーとデータフォルダー `%LOCALAPPDATA%\DeskUse` を削除してから、使っていた Tailscale ノードや Funnel を片付けます。

インストーラーがないため、Windows のインストール済みアプリの一覧には表示されません。手順はこの順番で進めてください。手順 1 と 3 ではプログラムを使いますが、手順 4 でそのプログラムを削除するためです。

以下のコマンドでは `C:\Tools\deskuse\deskuse.exe` を使っています。実際のプログラムフォルダーに読み替えてください。

## 1. AI クライアントから外す

- **ローカルのクライアント**（Claude Code、Cursor、Codex、VS Code など）：次のコマンドで、このパソコンで見つかったすべてのクライアントから `deskuse` のエントリーが削除されます。

  ```powershell
  C:\Tools\deskuse\deskuse.exe connect --remove --all
  ```

  この名前のエントリーがアドレスや別のプログラムになっている場合は、削除せずにそのことを表示します。クライアントの名前を付けて外してください（例：`connect --remove cursor`）。

  そのほかのクライアントやプロジェクトごとの設定にあるエントリーは、手動で削除します。プログラムをすでに削除してしまった場合も同じです。エントリーの場所は[各クライアントのページ](../clients/index.md)に載っています。削除したら、クライアントを再起動してください。
- **Gemini アプリ：** Gemini の設定にある Connected Apps から、カスタムアプリを削除します。スキルをアップロードした場合は、スキルも削除してください。[Gemini アプリ](../clients/gemini-app.md)と [Gemini のスキル](../guides/gemini-skill.md)を参照してください。
- **claude.ai または Claude Desktop のカスタムコネクター：** コネクターを削除します。[Claude Desktop と claude.ai](../clients/claude-desktop.md) を参照してください。
- **そのほかのリモートクライアント：** それぞれの設定からサーバーを削除します。

サーバーには、ペアリング済みのクライアントを一覧表示したり、アクセスを取り消したりする画面がありません。手順 5 でデータフォルダーを削除すると、パソコン側に保存されているトークンはすべて削除されます。

## 2. サーバーを止める

- **トレイで動いているもの：** トレイメニューを開き、**DeskUse を終了**を選びます。ターミナルウィンドウで起動した場合は、そのウィンドウで <kbd>Ctrl</kbd>+<kbd>C</kbd> を押します。
- **stdio で動いているもの：** それを起動した AI クライアントを閉じます。

正常に終了すると、トンネルも止まります。インストール済みの Tailscale クライアントの Funnel をサーバーが有効にしていた場合は、無効に戻します。

## 3. 自動起動を解除する

次を実行します。

```powershell
C:\Tools\deskuse\deskuse.exe autostart --disable
```

これで、ユーザーごとのスタートアップエントリーが削除されます。管理者権限は不要です。確認するには `autostart --status` を実行します。`enabled` が `false` になっていれば解除されています。

プログラムをすでに削除してしまった場合は、エントリーを手動で削除します。`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` の下にある値 `DeskUseRS` です。

```powershell
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'DeskUseRS'
```

このエントリーは Windows ユーザーごとに 1 つで、プログラムのすべてのコピーで共有されます。

**Chrome 拡張機能を設定していた場合は、** プログラムを削除する前に、次のコマンドも実行します。

```powershell
C:\Tools\deskuse\deskuse.exe chrome-uninstall
```

ネイティブ メッセージング ホストの登録と拡張機能のフォルダーが削除され、`config.json` の Chrome ツールがオフになります。そのあと、`chrome://extensions` で「DeskUse Browser Bridge」を削除します（Edge に読み込んでいた場合は `edge://extensions` でも削除します）。

すでにプログラムを削除してしまった場合は、手動で片付けます。`%LOCALAPPDATA%\DeskUse` の `chrome-extension`、`chrome-host`、`chrome-bridge` フォルダー（データフォルダーが別の場所にあっても、ここに作られます）と、`HKCU\Software\Google\Chrome\NativeMessagingHosts`、`HKCU\Software\Microsoft\Edge\NativeMessagingHosts`、`HKCU\Software\Chromium\NativeMessagingHosts` の下にある `com.deskuse.chrome_bridge` キーを削除してください。詳しくは [Chrome 拡張機能のガイド](../guides/chrome-extension.md#uninstall)を参照してください。

## 4. プログラムフォルダーを削除する

展開したフォルダー（たとえば `C:\Tools\deskuse`）を削除します。データフォルダーとスタートアップエントリー、それに Chrome 拡張機能を設定した場合のフォルダーと登録（手順 3）のほかに、サーバー自身が保持しているファイルはありません。`connect` を使った場合は、クライアントの設定ファイルと同じ場所に、DeskUse を追加する前のコピーが残っています。名前の末尾が `.before-deskuse`（複数ある場合は `.before-deskuse-2` など）のファイルです。不要なら削除してください。AI クライアントの要求で作られたファイルは、保存された場所にそのまま残ります。

## 5. データフォルダーを削除する

既定のデータフォルダーは `%LOCALAPPDATA%\DeskUse` です。

```powershell
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\DeskUse"
```

別の場所にある場合もあります。

- `--config <path>\config.json` を付けてサーバーを起動していた場合、データはその `config.json` のあるフォルダーにあります（ファイルで `data_dir` や `policy_path` を設定していない場合）。
- 環境変数 `DESKUSE_DATA_DIR` を設定していた場合、データはそのフォルダーにあります。削除後に、この環境変数も削除してください。

これらのフォルダーでは、下の表の項目を削除します。フォルダー自体は、ほかに何も入っていない場合にだけ削除してください。

削除するもの：

| 項目 | 内容 |
|---|---|
| `config.json` | 平文の設定とシークレット：ローカルベアラートークン、OAuth クライアントシークレット、トンネルのトークン |
| `policy.yaml` | 使用中のポリシー（自分で編集した内容を含む） |
| `oauth\store.json` | ペアリング済みのリモートクライアントと、そのアクセストークンとリフレッシュトークン（平文） |
| `recipes\` | AI が残した[レシピ](../guides/recipes.md)（1 つにつき 1 ファイル） |
| `tsnet_state\` | 同梱の Tailscale ノードのサインイン情報 |
| `cf_quick_home\` | Cloudflare のクイックトンネルを使った場合のみ |
| `console-address.txt` | ローカルコンソールのアドレス。2 回目に起動したときにコンソールを見つけるために使う |
| `exports\`、`logs\`、`sandbox_share\` | スキルの ZIP をここに作成した場合はその ZIP、HTTP リクエストのログ `mcp-http.log`、空のフォルダー |

ポリシーの変更内容を残したい場合は、先に `policy.yaml` をバックアップしてください。

## 6. Tailscale や Cloudflare を片付ける

必要な作業は、サーバーが使ったトンネルによって変わります。既定のトンネルモード `auto` では、Tailscale クライアントがインストールされていて動いていた場合はそれが使われ、そうでなければ同梱のサイドカーが使われました。stdio か `--tunnel none` だけを使っていた場合は、この手順は不要です。

| トンネル | 削除するもの |
|---|---|
| 同梱のサイドカー（`deskuse-tsfunnel.exe`） | サイドカーは独立したマシンとして tailnet に参加しています。名前は、`tunnel.tsnet_hostname` を変更していなければ `deskuse` です。Tailscale の管理コンソールで、そのマシンを削除してください。ローカルの DeskUse コンソールで「**Tailscale アカウントを切り替え…**」を使ったことがある場合、サイドカーは複数の tailnet に参加している可能性があります。サインインしたことのある Tailscale アカウントをそれぞれ確認してください。 |
| インストール済みの Tailscale クライアント | 追加のマシンはありません。**自分のパソコンを tailnet から削除しないでください。** Funnel が有効なまま残っている場合（クラッシュの後など）は、`tailscale funnel --https=443 off` で無効にします。 |
| Cloudflare の名前付きトンネル | 不要になったら、Cloudflare アカウントでトンネルとそのホスト名を削除します。 |
| Cloudflare のクイックトンネル、または `--tunnel none` | 作業はありません。 |

## チェックリスト

- [ ] どの AI クライアントにも `deskuse` が登録されていない。
- [ ] タスク マネージャーに `deskuse.exe` や `deskuse-tsfunnel.exe` のプロセスがない。
- [ ] `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` に `DeskUseRS` の値がない。
- [ ] プログラムフォルダーとデータフォルダーが削除されている。
- [ ] Chrome 拡張機能を使っていた場合：`chrome://extensions` に「DeskUse Browser Bridge」がなく、`%LOCALAPPDATA%\DeskUse` に `chrome-extension`、`chrome-host`、`chrome-bridge` フォルダーがない。
- [ ] Tailscale の管理コンソールに `deskuse` のマシンがない（サイドカーを使っていた場合）。

## 関連ページ

- [インストール](../start/install.md)：ファイルの置き場所。
- [設定リファレンス](../reference/config.md)
- [リモートアクセス](../guides/remote-access.md)
