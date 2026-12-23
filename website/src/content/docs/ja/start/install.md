---
title: "Windows に DeskUse をインストールする：ダウンロード・検証・起動"
description: "DeskUse の Windows 版リリースをダウンロードし、SHA-256 チェックサムを検証して、SmartScreen の警告に対処し、置き場所を決めるまでの手順です。"
sidebar:
  label: "インストール"
  order: 30
---

DeskUse をインストールするには、プロジェクトの GitHub のリリースから Windows 用の zip をダウンロードし、公開されている SHA-256 チェックサムと照合してから、`C:\Tools\deskuse` などの通常のフォルダーに展開します。インストーラーはなく、インストールが必要なランタイムもありません。

同じパソコン上の AI クライアントで使うには、あとコマンドを 1 つ実行するだけです。名前を指定せずに実行すると、見つかったクライアントを一覧表示します。`connect cursor` のように名前を指定すると、そのクライアントに DeskUse を追加します（[詳細](../reference/cli.md#connect)）。

```powershell
C:\Tools\deskuse\deskuse.exe connect
```

## 動作要件

| 要件 | 詳細 |
|---|---|
| Windows | Windows 11 上で開発しています。プログラムは Windows のバージョンを確認しません。Windows 10 は未検証です。 |
| 管理者権限 | 不要です。自動起動にも必要ありません（ユーザーごとのレジストリキーを使います）。通常のユーザーとして実行するほうが安全です。AI が実行するものはすべて、サーバーと同じ権限を持つためです。 |
| ランタイム | 不要です。Python、Node.js、.NET はいりません。シェルの操作には、Windows に付属の PowerShell と cmd を使います。 |
| デスクトップセッション | 画面のキャプチャには、ロックされていない対話型のデスクトップが必要です。画面がロックされていると、`Windows gave no picture of the screen (…)` で失敗します。 |
| 任意 | 内蔵の公開 HTTPS アドレスを使う場合は Tailscale アカウント、Cloudflare のトンネルを使う場合は `cloudflared`、Chrome ツールを使う場合はリモートデバッグポートを指定して起動した Chrome。 |

## zip の中身

リリースの zip は、すべてのインターフェース言語に共通の 1 つだけで、ファイル名は `DeskUse-v<version>-win64-universal.zip` です。バージョン 2.2.0 では、次のファイルが入っています。Releases ページが空の場合、リリースはまだ公開されていません。この一覧はリリース用のビルドスクリプトとワークフローに基づいています。

| ファイル | 役割 |
|---|---|
| `deskuse.exe` | MCP サーバー兼コマンドラインツール。AI クライアントが起動するのはこのプログラムです。 |
| `deskuse-tsfunnel.exe` | 同梱の Tailscale Funnel サイドカー。内蔵の公開 HTTPS アドレスにだけ使い、ローカルの stdio では不要です。`deskuse.exe` と同じフォルダーに置いてください。 |
| `start-deskuse.bat` | ローカルコンソール付きでサーバーを起動します（`serve --open-ui`）。ターミナルウィンドウが開きます。 |
| `start-deskuse-tray.vbs` | 同じ起動方法ですが、ターミナルウィンドウを開きません。サーバーはトレイで動きます。 |
| `start-deskuse-autostart.vbs` | サーバーを何も表示せずにトレイで起動します（`serve --silent`）。自動起動はこのファイルを使います。 |
| `policy.sample.yaml` | 組み込みの既定ポリシーの写しで、参照用です。実際に使われるポリシーはデータフォルダーに作成されます。 |
| `deskuse-computer-use.zip` | Gemini アプリ用の任意のスキル。[DeskUse のスキルを追加する](../guides/gemini-skill.md)を参照してください。 |
| `SHA256SUMS.txt` | zip に含まれるプログラム、スクリプト、スキル、Readme の各ファイルのチェックサム。 |
| `README_EN.txt`、`README_JA.txt`、`README_ZH.txt` | 同じ内容の短い Readme の英語版、日本語版、簡体字中国語版。 |
| `LICENSE.txt`、`THIRD-PARTY-LICENSES-rust.txt`、`THIRD-PARTY-LICENSES-go.txt` | ライセンスとサードパーティの通知。 |

## ダウンロードを検証する

リリース用のワークフローは、リリースごとに 2 種類の確認手段を公開します。リリースのすべてのファイルを列挙した `SHA256SUMS` ファイルと、zip、MCP Bundle（`.mcpb`）、2 つの `.exe` ファイルに対する GitHub のビルド証明（build attestation）です。

### SHA-256 チェックサムを確認する

1. [Releases ページ](https://github.com/huuufu/deskuse/releases)の最新のリリースから、Windows 用の zip と `SHA256SUMS` を同じフォルダーにダウンロードします。Releases ページが空の場合は、最初のリリースがまだ公開されていません。代わりに[ソースからビルド](../guides/build-from-source.md)してください。
2. PowerShell で zip のハッシュを表示します（`<release zip>` は実際のファイル名に置き換えてください）。

   ```powershell
   Get-FileHash -Algorithm SHA256 '.\<release zip>'
   ```

3. `SHA256SUMS` をテキストエディターで開き、zip のファイル名で終わる行を探します。その行の先頭にある長い値が、PowerShell が表示した `Hash` と一致している必要があります。大文字と小文字の違いは無視してかまいません。`Get-FileHash` は大文字で、`SHA256SUMS` は小文字で表示します。

値が一致しない場合は、ダウンロードしたファイルを削除し、実行しないでください。

展開後は、`SHA256SUMS.txt` を使って個々のファイルも同じ方法で確認できます。たとえば `Get-FileHash -Algorithm SHA256 C:\Tools\deskuse\deskuse.exe` のように実行します。

### ビルド証明を確認する

GitHub Actions でビルドされたリリースについては、各ファイルをどのワークフローがビルドしたかの署名付き記録を GitHub が保存しています。[GitHub CLI](https://cli.github.com/) をインストールしていれば、次のように確認できます。

```powershell
gh attestation verify '.\<release zip>' --repo huuufu/deskuse
gh attestation verify C:\Tools\deskuse\deskuse.exe --repo huuufu/deskuse
```

確認に通れば、そのファイルがリポジトリからプロジェクトのリリース用ワークフローでビルドされたことがわかります。プログラムが安全であることを示すものではありません。

## バイナリは署名されていない

`deskuse.exe` と `deskuse-tsfunnel.exe` はコード署名されていません。初回の実行時に Windows SmartScreen が「Windows によって PC が保護されました」と表示することがあり、スマート アプリ コントロールが有効なパソコンでは、Windows が実行をブロックすることがあります。まずダウンロードを検証してから、[「Windows によって PC が保護されました」：SmartScreen のブロックを解除して実行する](../help/smartscreen.md)の手順に従ってください。

## ファイルの置き場所

DeskUse は、プログラムとデータを別々の場所に置きます。

| フォルダー | 中身 | 書き込むのは |
|---|---|---|
| プログラムフォルダー（例：`C:\Tools\deskuse`） | zip から展開したファイル | あなた自身（サーバーはここには書き込みません） |
| データフォルダー（既定は `%LOCALAPPDATA%\DeskUse`） | `config.json`（設定とシークレット、平文）、`policy.yaml`（使用中のポリシー）、`oauth\store.json`（リモートクライアントとそのトークン、平文）、`tsnet_state\`（同梱の Tailscale ノードのサインイン情報）、そのほか `exports\`、`logs\`、`sandbox_share\`。あとから `recipes\` と、ローカルコンソールのアドレスを記録した `console-address.txt` も作成されます | サーバー（初回起動時） |

- プログラムをデータフォルダーに展開しないでください。サーバーはこのフォルダーを AI から保護しており、ここにはシークレットが保存されています。
- データフォルダーは秘密情報として扱ってください。クラウドストレージと同期したり、Issue に添付したりしないでください。
- 別のデータフォルダーを使うには、`--config <path>\config.json` を付けてサーバーを起動する（データはそのファイルと同じ場所に置かれます）か、環境変数 `DESKUSE_DATA_DIR` を設定します。
- データフォルダーと `config.json` がない場合は、`serve` が作成します。`connect`、`doctor`、`tools` は作成しません。

すべての設定は[設定リファレンス](../reference/config.md)で説明しています。

## 起動方法

| 方法 | 起動されるもの | 用途 |
|---|---|---|
| `deskuse.exe`（または `start-deskuse.bat`）をダブルクリック | ターミナルウィンドウで `serve --open-ui`：`127.0.0.1:18765` の HTTP サーバー、トレイアイコン、ブラウザーで開くローカルコンソール、トンネルモード `auto` | Gemini アプリなどのリモートクライアント |
| `start-deskuse-tray.vbs` | 上と同じ。ターミナルウィンドウは開きません | 上と同じ用途を、トレイで動かす場合 |
| `C:\Tools\deskuse\deskuse.exe serve --tunnel none --open-ui` | HTTP サーバー、トレイ、コンソール。トンネルなし | インターネットに何も公開せずに、ローカルで HTTP を使う場合 |
| `deskuse.exe serve --stdio` | あなたではなく、AI クライアントが起動します。HTTP サーバー、トレイ、コンソール、トンネルはありません。 | Claude Code、Cursor、Codex などのローカルクライアント。`deskuse.exe connect` で設定できます。[クイックスタート](./quickstart.md)を参照してください。 |

HTTP サーバーは、1 つの設定につき 1 つしか動きません。同じ設定ファイル（既定ではデータフォルダー内のもの）で 2 つ目を起動すると、動いているほうのコンソールを開いて終了します。HTTP サーバーを止めるには、トレイメニューで **DeskUse を終了**を選ぶか、そのターミナルウィンドウで <kbd>Ctrl</kbd>+<kbd>C</kbd> を押します。

コンソール、トレイメニュー、承認ダイアログは、Windows の表示言語に合わせて英語、簡体字中国語、日本語のいずれかで表示されます。それ以外の言語では英語になります。言語を指定するには `--lang en`、`--lang zh-CN`、`--lang ja` を付けて起動するか、`deskuse.exe config --language <tag>` で選択を保存します。コンソールのページにある言語の切り替えは、そのブラウザーで表示するウェブページの言語だけを変えます。

![DeskUse のコンソールの「接続」画面。クライアントを待っていることを示す行、クライアントが動く場所を選ぶ 3 つの選択肢、Gemini アプリの手順、その隣に MCP アドレスとペアリングコードがあります。上部のバーには「一時停止」と「停止」のボタンがあります。](../../../../assets/docs/start/console-ready-ja.webp)

*公開アドレスの準備ができたときのコンソール。ページは実物で、アドレスとペアリングコードは撮影用に用意した値です。*

### 初回起動時にトンネルモード `auto` が行うこと

プログラムをダブルクリックすると、トンネルモード `auto` が使われます。次の上から順に、最初に当てはまるものを選びます。

| パソコンの状態 | `auto` の動作 |
|---|---|
| `config.json` に Cloudflare の名前付きトンネルのトークンが設定されている | その Cloudflare トンネルを起動します。 |
| Tailscale クライアントがインストールされ、動いている | そのクライアントの Funnel をポート 443 で有効にしてサーバーに向けるため、サーバーにはそのマシン自身の `*.ts.net` アドレスで接続できるようになります。サーバーが Funnel を有効にした場合は、正常終了時に無効に戻します。 |
| `deskuse-tsfunnel.exe` がプログラムと同じフォルダーにある（通常はこれ） | 同梱のサイドカーを起動します。初回の起動では、Tailscale にサインインして Funnel を有効にするまで、何も公開されません。コンソールに各手順のリンクが表示され、既定ではサインインページがブラウザーで開きます。2 回目以降の起動では、保存されたサインイン情報を使い、アドレスを自動的に再び公開します。 |
| Tailscale クライアントがインストールされているが、動いていない | そのクライアントを使い、サインインが必要であることを知らせます。 |
| どれにも当てはまらない | Cloudflare のクイックトンネルを試します。`cloudflared` のインストールが必要です。 |

トンネル経由では `/mcp` に OAuth トークンが必要で、新しいクライアントがトークンを得るには、パソコンに表示される 6 桁のペアリングコードが必要です。ローカルコンソールは、このパソコンからの直接のリクエストにしか応答しません。同梱の Tailscale サイドカー経由のリクエストはすべて拒否します。インストール済みの Tailscale クライアントの Funnel や Cloudflare のトンネル経由のリクエストも拒否するかどうかは、検証していません（[詳細](../guides/remote-access.md#what-gets-exposed)）。ローカルのクライアントしか使わない場合は `--tunnel none` を付けて起動するか、`C:\Tools\deskuse\deskuse.exe config --tunnel-mode none` でそれを既定にしてください。トンネルについては[リモートアクセス](../guides/remote-access.md)で説明しています。

## アップデート

1. サーバーを止めます（トレイメニューの **DeskUse を終了**を選びます。stdio の場合は AI クライアントを閉じます）。[Chrome 拡張機能](../guides/chrome-extension.md)を使っている場合は、Chrome も閉じます。Chrome を開いている間は `deskuse.exe` が動き続け、Windows は実行中のプログラムを置き換えられません。
2. 新しいリリースをダウンロードして検証します。
3. プログラムフォルダーのファイルを新しいものに置き換えます。
4. Chrome 拡張機能を使っている場合は、`deskuse.exe chrome-install` を一度実行してから Chrome を開きます。[Gemini アプリ用のスキル](../guides/gemini-skill.md)を使っている場合は、新しいものをアップロードします。

設定、ポリシー、ペアリング済みのクライアントは、データフォルダーに残ります。

古いバージョンは、自分が知らない設定を無視します。2.1.1 に戻すと、**見るだけで操作しない**は効かなくなり、そのバージョンの `config` コマンドを実行すると、そうした設定が `config.json` から消えます。戻す前に、このファイルのコピーを残しておいてください。

プログラムを別のフォルダーに移した場合、プログラムを起動する側の設定には古いパスが残っています。新しいフォルダーの `deskuse.exe` で、次のコマンドをもう一度実行してください。`--config` オプションを使っている場合は、同じものを付けます。

- `connect`（お使いの AI クライアントの名前を指定します）
- `autostart --enable`（自動起動を有効にしていた場合）
- `chrome-install`（[Chrome 拡張機能](../guides/chrome-extension.md)を使っている場合）

DeskUse を削除する方法は、[アンインストールしてデータをすべて削除する](../help/uninstall.md)を参照してください。

## パッケージマネージャー

インストーラーはなく、DeskUse はまだ winget、Scoop、Chocolatey、crates.io、MCP Registry のいずれからも入手できません。リリース用のワークフローは、winget と Scoop のマニフェスト、MCP Registry のエントリー、MCP Bundle（`.mcpb`）をリリースファイルとして用意しますが、どれもまだどこにも提出されておらず、バンドルはどのクライアントでも検証していません。リリースの zip をダウンロードしてください。
