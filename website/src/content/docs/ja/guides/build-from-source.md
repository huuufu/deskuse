---
title: "DeskUse をソースからビルドする"
description: "Windows で Rust のワークスペースと Go 製のトンネル用サイドカーをビルドし、テストを安全に実行する方法と、リリース用スクリプトが行う処理を説明します。"
sidebar:
  label: ソースからビルド
  order: 100
---

Windows で DeskUse をソースからビルドするには、MSVC ターゲット付きの最新の安定版 Rust ツールチェーンをインストールし、`cargo build --release --locked -p winuse-cli` を実行します。Go 製のトンネル用サイドカーは、Tailscale のトンネルが必要な場合だけビルドしてください。テストを実行する前には、必ず `DESKUSE_DATA_DIR` を一時的なフォルダーに設定してください。

以下の手順は、リポジトリのルートにある `CONTRIBUTING.md` に沿っています。そちらでは、コミットメッセージやプルリクエストについても説明しています。コードの構成については、[しくみ](../concepts/how-it-works.md#the-crates)をご覧ください。

## 必要なもの

| ツール | 用途 | 備考 |
| --- | --- | --- |
| Windows 11 x64 | 実行とテスト | Win32 のコードはすべて Windows 専用です。ほかのバージョンの Windows は未検証です。 |
| Rust（安定版）、`x86_64-pc-windows-msvc` ターゲット、`rustfmt`、`clippy` | サーバー | サポートする最小バージョンは 1.89 です（`Cargo.toml` の `rust-version`）。CI は最新の安定版ツールチェーンでビルドしています。 |
| Microsoft C++ Build Tools（「C++ によるデスクトップ開発」、Windows SDK を含む） | MSVC のリンカー | MSVC 用の Rust ターゲットに必要です。 |
| Go（`sidecars/tsfunnel/go.mod` に記載のバージョン） | トンネル用サイドカー `deskuse-tsfunnel.exe` のビルドのみ | `GOTOOLCHAIN` が既定の設定であれば、古い Go でも、必要なバージョンを自動的にダウンロードします。 |

[rustup](https://rustup.rs/) で Rust をインストールしてから、次のコマンドを実行します。

```powershell
rustup toolchain install stable --component rustfmt --component clippy
```

サーバーのビルドにも実行にも、Python、Node.js、.NET は不要です。

## サーバーをビルドする

リポジトリのルートで、次の手順を実行します。

1. ワークスペース全体をデバッグビルドします。

   ```powershell
   cargo build --workspace
   ```

2. バイナリをリリースビルドします。

   ```powershell
   cargo build --release --locked -p winuse-cli
   ```

   ビルド結果は `target\release\deskuse.exe` です。リリースプロファイルでは、thin LTO とコード生成ユニット 1 つを使い、シンボルを取り除きます。`.cargo\config.toml` で C ランタイムを静的にリンクする（`-C target-feature=+crt-static`）ため、このプログラムには Visual C++ 再頒布可能パッケージが不要です。ただし、環境変数 `RUSTFLAGS` か `CARGO_ENCODED_RUSTFLAGS` が設定されていると、cargo はこのファイルのフラグを無視します。

3. パソコン上の何も変更せずに、動作を確認します。

   ```powershell
   .\target\release\deskuse.exe --version
   .\target\release\deskuse.exe doctor
   ```

   `doctor` は読み取りだけを行い、設定ファイルも作成しません。インストール済みのコピーと並べて、ソースからビルドしたものの `serve` を起動するのは、[開発用に 2 つ目のインスタンスを実行する](./dev-instance.md)を読んでからにしてください。

## トンネル用サイドカーをビルドする（任意）

`deskuse-tsfunnel.exe` は独立した Go のプログラムです。組み込みの Tailscale ノードとして動き、ローカルのサーバーに Tailscale Funnel 経由で到達できるようにします。必要になるのは、トンネルのモード `tsnet` と `auto` をテストする場合だけです。サーバーは、`config.json` の `tunnel.tsnet_path`、`deskuse.exe` と同じフォルダー、データフォルダーの中の `bin\` フォルダー、`PATH` の順にこれを探します。

```powershell
cd sidecars\tsfunnel
$env:CGO_ENABLED = "0"
go vet ./...
go build -trimpath -o ..\..\target\release\deskuse-tsfunnel.exe .
cd ..\..
```

出力先を `target\release\` にすると、リリースバイナリの隣に置かれるため、サーバーがこれを見つけられます。

リリース用スクリプトは、使わない Tailscale の機能を除外し、シンボルを取り除くための追加のフラグを付けてビルドします：`-buildvcs=false -trimpath -tags ts_omit_aws,ts_omit_ssh,ts_omit_webclient,ts_omit_taildrop,ts_omit_drive,ts_omit_bird,ts_omit_capture,ts_omit_kube,ts_omit_systray,ts_omit_tap,ts_omit_wakeonlan,ts_omit_tpm -ldflags="-s -w"`。これらのタグを付けたビルドが失敗した場合は、タグなしでビルドし直します。

## 言語別のビルド

ユーザーインターフェース（コンソール、トレイ、ダイアログ）の言語は実行時に決まります。`--lang <tag>`、環境変数 `DESKUSE_LANG`、`config.json` の `"language"`（`deskuse config --language <tag>` で設定します）、Windows の表示言語の順に調べ、どれもなければ英語になります。英語は常に組み込まれます。各翻訳は Cargo フィーチャー `locale-<tag>`（現在は `locale-ja` と `locale-zh-cn`）で、どちらも既定のフィーチャーです。そのため、オプションなしの `cargo build` で、リリースで配布しているユニバーサルビルドができます。単一ロケールのバイナリには、ほかの言語のカタログは含まれません。

```powershell
cargo build --release --locked -p winuse-cli --no-default-features --features locale-ja
cargo build --release --locked -p winuse-cli --no-default-features   # English only
```

どのビルドにも同じ既定のポリシー `config/default_policy.yaml` が組み込まれ、そのリスクキーワードは英語、日本語、中国語を対象にしています。モデルに送られるツールの説明とエラーメッセージは、どのビルドでも英語です。UI の言語を追加する方法は、`locales/README.md` で説明しています。

## テストを実行する

:::danger[先に DESKUSE_DATA_DIR を設定してください]
一部のテストは、既定の設定を使います。`DESKUSE_DATA_DIR` を設定していないと、それらのテストは、実際にインストールしているコピーのデータフォルダーである `%LOCALAPPDATA%\DeskUse` に書き込みます。
:::

1. この PowerShell セッションのデータフォルダーを、一時的なフォルダーに向けます。

   ```powershell
   $env:DESKUSE_DATA_DIR = Join-Path $env:TEMP "deskuse-test-data"
   ```

2. テストを実行します。

   ```powershell
   cargo test --workspace --locked
   ```

実際のデスクトップを必要とするテストは、既定では無視されます。これらはマウスを動かし、ウィンドウを表示し、文字を入力するため、誰も使っていないデスクトップでだけ実行してください。2 つ目のコマンドのテストのうち、名前が `quietly` で始まるものは、マウスを動かさず、ウィンドウを前面に出すこともありません。それだけを実行するには、`--` の前に `quietly` を加えます。

```powershell
cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
cargo test -p winuse-mcp --test desktop -- --ignored --test-threads=1 --nocapture
```

CI と同じように単一ロケールの構成をテストするには、`--workspace` を付けたまま、フィーチャーを `winuse-common` 経由で指定します。`-p <crate>` を付けて実行すると、英語だけのビルドになります。

```powershell
cargo test --workspace --locked --no-default-features
cargo test --workspace --locked --no-default-features --features winuse-common/locale-ja
cargo test --workspace --locked --no-default-features --features winuse-common/locale-zh-cn
```

そのほかのテストがパソコン上で行うことは次のとおりです。

- ほかのマシンへのネットワーク接続は開きません。HTTP と OAuth のテストは、テストプロセスの中でルーターを直接動かします。`127.0.0.1` で小さなサーバーを起動するテストも少数あります。
- 非表示の PowerShell プロセスを起動し、また終了させます。
- 少数のテストは、マウスやキーボードの入力を要求し、サーバーがそれを拒否することで成功します（閲覧のみ、古い観測、存在しないウィンドウ）。このうちどれかが失敗し始めた場合は、そのテストが確認しているガードが壊れていて、テストが実際にデスクトップへ入力を送るおそれがあります。繰り返し実行せず、`-- --skip <test name>` でスキップして原因を調べてください。

## フォーマットと lint

プルリクエストを作成する前に、次のコマンドを実行してください。

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --no-default-features -- -D warnings
cargo test --workspace --locked          # with DESKUSE_DATA_DIR set
cd sidecars\tsfunnel; go vet ./...; cd ..\..   # only if you changed the sidecar
```

リリース用スクリプトは clippy を `-D warnings` 付きで実行するため、警告が 1 つでもあるとリリースビルドは失敗します。

## リリースをパッケージする

`scripts\build-release.ps1` は、配布用のフォルダーと zip を 1 つずつ作成します。パラメーターは次のとおりです。

| パラメーター | 働き |
| --- | --- |
| `-Locales` | `all`（既定）ではユニバーサルバイナリをビルドします。`ja` のようなタグをカンマ区切りで並べると、英語とそれらの言語を含むビルドになります。`en` では英語だけのビルドになります |
| `-OutDir` | 出力フォルダーです。既定はリポジトリ内の `release-artifacts\universal`（または選んだタグの名前）で、git の管理対象外です |
| `-SkipChecks` | clippy とテストを省略します |
| `-SidecarExe` | `deskuse-tsfunnel.exe` をビルドせず、ビルド済みのものを使います |
| `-SelfTest` | スクリプト自身のヘルパー関数を確認し、ビルドせずに終了します |

ビルドでは、次の処理を行います。

1. 出力フォルダーを準備します。実行中のプロセスを停止することはありません。以前のバージョンのスクリプトが使っていた出力フォルダー、実行中の DeskUse が使っているフォルダー、スクリプト自身が作成したのではない空でないフォルダーは、出力先として受け付けません。中身を空にするのは、以前にスクリプト自身が作成したフォルダーだけです。
2. 選んだ言語について、clippy を `-D warnings` 付きで実行し、`cargo test --workspace` を実行します。その際、`DESKUSE_DATA_DIR` には、スクリプト専用の一時フォルダーが設定されます。
3. Go のサイドカーをビルドします。Go は `PATH` 上（またはリポジトリのフォルダーの隣にある `..\.toolchain\go\bin\go.exe`）にある必要があります。Go がなければ、`-SidecarExe` を指定しない限り、スクリプトは停止します。
4. ユーザーやリポジトリのパスが埋め込まれないように、静的な C ランタイムと `--remap-path-prefix` を使ってリリースバイナリをビルドします。次の場合は失敗します。どちらかの実行ファイルが Windows に含まれない C ランタイムの DLL を必要とする場合、バイナリ内にそうしたパスが見つかった場合、選んだ言語が含まれていない場合、除外した言語のテキストが見つかった場合です。
5. バイナリ、サイドカー、3 つのランチャー、`policy.sample.yaml` という名前にした既定のポリシー、`README_EN.txt`（組み込んだ言語に応じて `README_JA.txt` / `README_ZH.txt` も）、スキルのバンドル `deskuse-computer-use.zip`（`build-skill` で作成）を出力フォルダーにコピーします。
6. チェックサムを小文字で記した `SHA256SUMS.txt` と、zip ファイル `DeskUse-v<version>-win64-universal.zip`（単一ロケールのビルドでは `universal` の代わりにタグが入ります）、およびその `.sha256` ファイルを書き出します。

:::caution[リリース用スクリプトを実行する前に]
- `-SkipChecks` を指定しない限り、スクリプトは clippy とテスト一式を実行します。テストは非表示の PowerShell プロセスを起動します（[テストを実行する](#run-the-tests)）。
- 出力先には専用のフォルダーを指定してください。スクリプトは、自分で作成したのではないファイルを含むフォルダーを空にすることを拒否します。
- 普段の作業にはスクリプトは不要です。`cargo build` で十分です。
:::

スクリプトは、バイナリへの署名、インストーラーの作成、バージョン番号の更新は行いません。

## 関連ページ

- [ハウツーガイド](./index.md)
- [開発用に 2 つ目のインスタンスを実行する](./dev-instance.md)
- [DeskUse のしくみ](../concepts/how-it-works.md)
- [セキュリティモデル](../concepts/security-model.md)
- [コマンドラインリファレンス](../reference/cli.md)
