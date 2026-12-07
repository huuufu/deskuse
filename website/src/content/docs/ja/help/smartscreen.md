---
title: "「Windows によって PC が保護されました」：SmartScreen のブロックを解除して実行する"
description: "DeskUse はまだコード署名されていません。SmartScreen とスマート アプリ コントロールの表示、先にダウンロードを検証する方法、ブロックを解除して実行する方法を説明します。"
sidebar:
  label: "SmartScreen の警告"
  order: 20
---

DeskUse のバイナリはコード署名されていないため、Windows に「Windows によって PC が保護されました」と表示されます。ダウンロードを検証したうえで、**詳細情報**、**実行**の順に選ぶか、実行する前にファイルのブロックを解除してください。

## この警告が表示される理由

Microsoft Defender SmartScreen は、ダウンロードしたプログラムを 2 つのシグナルで確認します。誰がファイルに署名したか、そしてそのファイルそのものを問題なく実行した人がどれだけいるか、です。DeskUse には、まだどちらもありません。

- `deskuse.exe` と `deskuse-tsfunnel.exe` はコード署名されていません。署名の予定時期は決まっていません。
- Microsoft によると、署名されていないファイルの評価（レピュテーション）は「ファイルの新しいバージョンごとに、評価ゼロから積み上げる必要がある」とされています。そのため、新しいリリースのたびに警告が再び表示されることがあります。

出典：Microsoft、[SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)。

この警告は、プログラムが有害かどうかを示すものではありません。Windows がそのプログラムを知らない、ということを示しているだけです。

## 先にダウンロードを検証する

Windows の警告を越えて実行する前に、そのファイルがプロジェクトの公開したものであることを確認してください。

1. zip の SHA-256 ハッシュを、リリースの `SHA256SUMS` ファイルと照合します。
2. 必要に応じて、`gh attestation verify` で GitHub のビルド証明（build attestation）を確認します。

コマンドは[インストール：ダウンロードを検証する](../start/install.md#verify-the-download)にあります。確認に失敗した場合は、ファイルを削除し、実行しないでください。

## SmartScreen の警告を越えて実行する

### 方法 1：そのまま実行する

1. `deskuse.exe` をダブルクリックします。
2. 「Windows によって PC が保護されました」と表示されたら、**詳細情報**を選びます。
3. 表示されたアプリ名が `deskuse.exe` であることを確認してから、**実行**を選びます。

新しいバージョンはどれも評価ゼロから始まるため、バージョンごとに警告が再び表示されると考えてください。

**実行**ボタンが表示されない場合は、組織のポリシーで許可されていない可能性があります。Microsoft は「エンタープライズ ポリシーによって、続行を完全に禁止できる」と説明しています。IT 部門に問い合わせてください。

### 方法 2：ファイルのブロックを解除する

Windows はインターネットからダウンロードしたファイルに印を付け、SmartScreen はその印の付いたファイルを確認します。ダウンロードを検証した後であれば、この印を取り除くことができます。

- **エクスプローラー：** ファイルを右クリックして**プロパティ**を選び、**全般**タブで**許可する**をオンにしてから **OK** を選びます。
- **PowerShell：** プログラムフォルダー内のすべてのファイルのブロックを一度に解除します。

  ```powershell
  Get-ChildItem C:\Tools\deskuse | Unblock-File
  ```

`Unblock-File` は `Zone.Identifier` の印を取り除くもので、プロパティの**許可する**と同じ働きをします。出典：Microsoft、[Unblock-File](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/unblock-file)。

stdio のクライアントだけを使う場合は、クライアントが `deskuse.exe` を自分で起動するため、このダイアログを一度も見ないこともあります。AI クライアントが起動したプログラムを SmartScreen がどう扱うかは検証していません。クライアントを接続する前にフォルダーのブロックを解除しておけば、その挙動に左右されずに済みます。

## スマート アプリ コントロール

スマート アプリ コントロールは、SmartScreen よりも厳しい Windows 11 の機能です。Microsoft のドキュメントによると、この機能は次のように動作します。

- 「ファイルに肯定的な評価がない限り、署名されていないファイルの実行をブロックする」。
- 確認を「インターネットからダウンロードしたファイルだけでなく、すべての実行可能ファイルに」適用する。
- 「個々のアプリについてスマート アプリ コントロールの保護を回避する方法はない」。

出典：Microsoft、[SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) と [Smart App Control FAQ](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003)。

スマート アプリ コントロールを有効にした状態での DeskUse の動作は検証していません。Microsoft の説明からすると、`deskuse.exe` はブロックされ、リモートアクセスのためにサーバーが `deskuse-tsfunnel.exe` を起動するときも、それがブロックされると考えられます。Microsoft はアプリごとの例外はなく、確認はすべての実行可能ファイルが対象だとしているため、「実行」やブロックの解除で回避できるとは考えないでください。

選べる方法は次のとおりです。

- **別のパソコンか仮想マシンを使う**（スマート アプリ コントロールが無効なもの）。DeskUse を試すなら、そもそも仮想マシンが適しています。[仮想マシン（VM）や別の Windows アカウントで実行する](../guides/run-in-a-vm.md)を参照してください。
- **スマート アプリ コントロールを無効にする**：Windows セキュリティ アプリの設定で行います（Microsoft の FAQ では、その「アプリとブラウザー コントロール」のセクションを案内しています）。無効にすると、このプログラムだけでなく、パソコン上のすべてのプログラムに対する保護がなくなります。先に Microsoft の [Smart App Control FAQ](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003) を読んでください。この機能を再び有効にできる場合とできない場合が説明されています。
- **署名付きのリリースを待つ**。予定時期は決まっていません。

## ウイルス対策ソフトの警告

ダウンロードしたファイルが本物でも、ウイルス対策ソフトが DeskUse を検出することがあります。このプログラムは、一部のマルウェアと同じことをするためです。

- 画面をキャプチャする。
- ほかのプログラムにマウスとキーボードの入力を送り、物理的な入力を監視する（あなたがマウスを使ったときに一時停止するため）。
- シェルコマンドを実行する。
- パソコンにインターネットから接続できるようにするトンネルを起動できる（`deskuse-tsfunnel.exe`）。

ウイルス対策ソフトがファイルを検出した場合は、次のようにしてください。

1. ファイルを `SHA256SUMS` とビルド証明で検証します（[インストール：ダウンロードを検証する](../start/install.md#verify-the-download)を参照）。
2. ファイルが本物であれば、誤検出としてウイルス対策ソフトのベンダーに報告します。Microsoft Defender の場合は、[Microsoft Security Intelligence の提出ポータル](https://www.microsoft.com/en-us/wdsi/filesubmission)を使います。
3. どの製品がどのファイルのどのバージョンを検出したかを、プロジェクトに知らせてください（[質問と不具合報告](./support.md)を参照）。

DeskUse を実行するために、ウイルス対策ソフトを無効にしないでください。

## 関連ページ

- [DeskUse のインストール](../start/install.md)
- [トラブルシューティング](./troubleshooting.md)
- [既知の制限](./known-limitations.md)
- [セキュリティモデル](../concepts/security-model.md)
