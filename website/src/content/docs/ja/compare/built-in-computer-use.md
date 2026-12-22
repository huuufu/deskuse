---
title: "Claude・Codex・Gemini 内蔵の Computer Use と MCP サーバーの比較"
description: "Claude Desktop と ChatGPT デスクトップアプリは Windows で Computer Use を内蔵、Gemini は Mac のみ。MCP サーバーが合う場面を説明。"
sidebar:
  label: 内蔵の Computer Use との比較
  order: 20
---

Claude Desktop と OpenAI の ChatGPT デスクトップアプリ（Codex 付き）は Windows で Computer Use（AI にパソコンを操作させること）を内蔵しており、Gemini アプリが内蔵しているのは Mac だけです。DeskUse のような MCP サーバーは独立したプログラムで、どの MCP クライアントにも Windows での Computer Use を提供できますが、そのぶん設定と安全対策を自分で行う必要があります。

:::note[この比較の確認状況]
**最終確認日：2026-12-03。** ベンダーに関する記述は各ベンダー自身のページに基づいており、リンクは表にあります。プラン、地域、名称は頻繁に変わるため、常にベンダーのページの記載を正としてください。DeskUse に関する記述はソースコードに基づきます。
:::

## 各ベンダーが現在提供しているもの

| | Claude Desktop | ChatGPT デスクトップアプリ（Codex） | Gemini アプリ |
|---|---|---|---|
| 対応プラットフォーム | macOS と Windows | macOS と Windows | Mac のみ |
| 利用できる人 | Pro、Max、Ultra プラン（Cowork と Claude Code で利用）。Team と Enterprise はベータで、オーナーが有効にするまではオフ | 「ChatGPT Work and Codex」（ChatGPT Work と Codex）、対応地域のみ。ワークスペースの管理者が制限できる | 米国の Google AI Plus・Pro・Ultra の契約者、18 歳以上、個人の Google アカウント、英語 |
| 権限 | アプリケーションごとに、アクセスの前に確認。アプリのブロックリスト。ブラウザーと、投資・取引・暗号資産の多くのアプリは閲覧のみ。ターミナルとコードエディターでは、クリックとスクロールはできるが入力はできない | アプリを使う前に確認し、「Always allow」の選択肢がある。ターミナルアプリと ChatGPT 自体は自動操作できない | 使えるアプリを自分で選ぶ。サインインや支払いの場面では一時停止し、機密性の高い操作の前に確認することがある |
| 画面の使い方 | デスクトップ上で直接操作。ページには「Computer use has no sandbox between Claude and your applications.」（Computer Use では、Claude とアプリケーションの間にサンドボックスはない）とある | Windows ではアクティブなデスクトップ上で動作し、バックグラウンドでは動作できない。ポインターが動き、前面のウィンドウが占有されることを想定しておく必要がある | 専用の別ウィンドウで動作するため、その間も画面を使い続けられる |
| ページに記載のそのほかの安全策 | プロンプトインジェクションの兆候をスキャン。いつでも停止できる | タスクの停止や操作の引き取りがいつでもできる | ワンクリックで停止 |
| 出典 | [Anthropic のヘルプ](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer) | [OpenAI のドキュメント](https://learn.chatgpt.com/docs/computer-use) | [Gemini のリリースノート（2026-11-19）](https://gemini.google/release-notes/) |

OpenAI のページでは現在、この機能を ChatGPT デスクトップアプリの Computer Use として説明しており、「with ChatGPT Work and Codex」（ChatGPT Work と Codex で）利用できるとしています。Windows の最小バージョンは記載されていません。

### Windows での Gemini の Computer Use

2026-12-03 時点で、Windows 向けの Gemini の Computer Use はありません。Google の 2026-11-19 のリリースノートは Mac 向け Gemini アプリでの提供を紹介しており、Windows デスクトップアプリについてはリリースノートで何も発表されていません。2026-09-24 の報道（[Android Authority](https://www.androidauthority.com/gemini-tasks-mode-desktop-leak-3715259/)）は、Google が「the Gemini desktop app」（Gemini デスクトップアプリ）で Tasks モードと Computer Use の設定をテストしていると伝えましたが、どのプラットフォームかは書かれておらず、Google による発表でもありません。

Windows で現在使えるのは、Gemini アプリの**カスタムアプリ**です。自分の MCP サーバーを HTTPS アドレスで追加すると、Gemini がそのサーバーのツールを呼び出します。DeskUse は、そのようなサーバーとして使えます。Google はカスタムアプリを一部のアカウントに限定しています。条件と設定手順は [Gemini アプリのページ](../clients/gemini-app.md)にあります。

### モデル API の Computer Use

Anthropic の [Computer Use ツール](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool)と Google の [Gemini API Computer Use](https://aistudio.google.com/docs/computer-use) は開発者向けです。モデルは操作を提案するだけで、スクリーンショットの取得、クリックの実行、ループの制御は自分のアプリケーションが行います。これは内蔵機能と MCP サーバーに並ぶ 3 つ目の選択肢で、「パソコン上のツール」の部分を自分で書くことになります。

## 内蔵版が優れている点

- **ベンダー自身が提供し、サポートする。** ベンダーが開発し、安全対策を施し、サポートします。追加のインストールは不要で、未署名のプログラムを実行することもありません。
- **アプリごとの許可。** Claude と ChatGPT は各アプリケーションを使う前に確認し、Claude ではアプリをブロックできます。DeskUse には、アプリごとの確認はありません。既定では機密ウィンドウ（パスワードマネージャー、資格情報の入力画面）以外のどのウィンドウでも操作し、`--strict-approvals` を付けて起動しない限り、高リスクの操作も確認なしで実行します。
- **ターミナル。** Claude はターミナルに入力できず、ChatGPT はターミナルアプリを自動操作できません。既定のモードの DeskUse では、ターミナルウィンドウへの入力もシェルコマンドの実行も確認なしで行われます。例外は、常に拒否される破壊的なコマンドの一覧だけです。
- **プロンプトインジェクションのチェック。** Anthropic は、プロンプトインジェクションの兆候をスキャンしているとしています。DeskUse は、画面のテキストを信頼できない内容としてモデルに示すだけで、モデルがそれをデータとして扱うことを強制する仕組みはありません。
- **ユーザーと並行して作業する。** Gemini の Mac 向け機能は専用のウィンドウで動作します。macOS 15 以降の Claude は、バックグラウンドのウィンドウで作業できます。Windows では、OpenAI の機能は前面のウィンドウを占有します。DeskUse は、実際の入力を送るときはマウスとキーボードをユーザーと共有します。指示すれば、どちらも使わずに[ユーザーのウィンドウの後ろにあるウィンドウで作業](../guides/work-in-background.md)しますが、ドラッグ、右クリック、一部のメニューでは、ウィンドウを前面に出す必要があります。

## MCP サーバーで得られるもの

- **1 つのプログラムを複数のクライアントで。** 同じ DeskUse を、Claude Code、Cursor、Codex、VS Code、Gemini CLI、Antigravity、Cline などの MCP クライアントで使えます。AI クライアントを替えても、パソコンを操作する仕組みは変わりません。これらの設定はいずれもまだエンドツーエンドで検証されておらず、それぞれベンダーのドキュメントに従っています。
- **リモートエンドポイント。** カスタム MCP サーバーを受け付けるクラウド上のアプリ（Gemini アプリのカスタムアプリ、claude.ai のカスタムコネクター）から、HTTPS でパソコンに接続できます。DeskUse には Tailscale Funnel で公開アドレスを得る仕組みが同梱されており（Tailscale アカウントが必要）、新しいクライアントを OAuth とペアリングコードで保護します。どちらのクラウド経由の接続もまだエンドツーエンドで検証されておらず、Gemini アプリはカスタムアプリを追加できるユーザーを制限しています。
- **GUI 以外も 1 つのツールで。** シェルセッション、ファイルツール、Excel・Word・PDF・CSV の読み取り、`.xlsx` と `.docx` の新規作成が、マウスとキーボードと同じツールにまとまっているため、モデルはすべての手順を GUI のクリックで進める必要がありません。
- **読めて変更できるルール。** ポリシーはパソコン上のファイルです。どの操作が高リスクと判定されるかを確認でき、独自の語句やアプリを追加でき、どのルールが常に有効かを確認できます。ルールは文字列パターンであり、サンドボックスではありません。
- **読めるソースコード。** サーバー全体が MIT ライセンスのオープンソースです。

ただし、負担があるのも事実です。インストール、更新、設定の判断は自分で行います。バイナリはコード署名されていません。承認プロンプトは既定で無効です。何かに接続する前に、[セキュリティモデル](../concepts/security-model.md)を読んでください。

## どちらを使うか

次の場合は、AI アプリに内蔵の Computer Use を使ってください。

- 使うのはそのアプリだけで、お使いのプラットフォームとプランでそのアプリの Computer Use が使える
- ベンダーによるアプリごとの許可プロンプトとサポートがほしい
- 別のプログラムを動かしたり保守したりしたくない

次の場合は、DeskUse のような MCP サーバーを使ってください。

- 複数の AI クライアントを使っている、または Windows で Computer Use を内蔵していないクライアント（Cursor、VS Code、Gemini CLI、Cline、Gemini アプリ）を使っている
- クラウド上のアプリから HTTPS で Windows パソコンに接続したい
- シェル、ファイル、文書を、画面と同じツールで扱いたい
- 確認なしで実行される操作を決めるルールを、読んで変更したい

両者は併用できます。同じデスクトップで両方を動かす場合は、一度に 1 つのタスクだけを実行してください。どちらも同じマウスを動かし、同じウィンドウに入力するためです。

## 関連ページ

- [すべての比較](./index.md)
- [DeskUse と Windows-MCP の比較](./windows-mcp.md)
- [Computer Use とは？AI が Windows パソコンを操作するしくみ](../concepts/computer-use.md)
- [AI クライアントの接続](../clients/index.md)
