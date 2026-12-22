---
title: "質問と不具合報告の方法"
description: "DeskUse について質問する場所、役に立つ不具合報告の書き方、セキュリティ上の問題を非公開で報告する方法を説明します。"
sidebar:
  label: "質問と不具合報告"
  order: 60
---

質問は GitHub Discussions で、不具合やクライアントの動作結果は Issue のフォームで報告してください。セキュリティ上の問題は、公開の Issue ではなく、必ずリポジトリの非公開の「Report a vulnerability」フォームから報告してください。

DeskUse は保守担当者 1 人の小さなプロジェクトです。有償のサポートはなく、回答までの時間はベストエフォートです。

## 問い合わせ先

| したいこと | 窓口 |
| --- | --- |
| 設定方法や機能の使い方を質問する | [GitHub Discussions](https://github.com/huuufu/deskuse/discussions) |
| 不具合を報告する | [不具合報告フォーム](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml) |
| AI クライアントで動いたかどうかを伝える | [クライアント互換性フォーム](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) |
| 機能を提案する | [機能リクエストフォーム](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml) |
| 言語の追加を依頼する、翻訳を直す | [翻訳フォーム](https://github.com/huuufu/deskuse/issues/new?template=translation.yml) |
| セキュリティの脆弱性を報告する | [Report a vulnerability](https://github.com/huuufu/deskuse/security/advisories/new)（非公開）。[下記](#report-a-security-problem-privately)を参照してください。 |

空の Issue は作成できないようにしています。Issue はすべて、いずれかのフォームから作成します。

## 質問する前に

1. `doctor` を実行し、その出力を保存しておきます。

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   JSON のレポートを 1 つ出力するだけで、何も変更しません。
2. 表示されたメッセージそのものを、[トラブルシューティング](./troubleshooting.md)と[エラーコードリファレンス](../reference/error-codes.md)で調べます。
3. [既知の制限](./known-limitations.md)と[よくある質問](./faq.md)を確認します。不具合ではなく、ドキュメントに記載済みの制限であることもあります。
4. 既存の Issue と Discussions を検索します。

## 役に立つ不具合報告を書く

[不具合報告フォーム](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml)では、次の項目を尋ねます。あらかじめ用意しておいてください。

| 項目 | 調べ方 |
| --- | --- |
| DeskUse のバージョン | `deskuse.exe --version` |
| Windows のバージョンとビルド | `winver` を実行 |
| MCP クライアント | クライアントの名前とバージョン（例：Claude Code、Gemini アプリ） |
| トランスポート | stdio、ローカルの HTTP、トンネル経由の HTTP |
| トンネルモード | `auto`（既定）、`tsnet`、`tailscale`、`quick`、`named`、`none` |
| 承認モード | 既定（プロンプトなし）または `--strict-approvals` |
| 起きたこと | コードを含むエラーメッセージそのもの（例：`FOCUS_FAILED: …`） |
| 再現手順 | AI に何を頼み、AI が何を呼び出したか（クライアントのツールログから） |
| `doctor` の出力 | 上の手順で得た JSON（次の節に従って情報を取り除いたもの） |
| ターミナルの出力やログ | 下記を参照 |

**ログの場所。** サーバー自身のログはファイルに書き出されません。HTTP モードでは、データフォルダーの `logs\mcp-http.log` に、クライアントが MCP と OAuth のエンドポイントに送ったリクエストと返したステータスが 1 件につき 1 行記録されます（引数、結果、トークンは含みません）。クライアントが接続の切断を報告したときの確認に使えます。サーバーのログの行を見るには、`start-deskuse.bat` かターミナルから起動します。すると、起動時のバナーとログの行を確認できます。stdio モードでは、ログは標準エラー出力に送られ、AI クライアントが収集します。どこで読めるかは、[各クライアントのページ](../clients/index.md)に記載しています。

## 公開してはいけない情報を先に取り除く

公開の Issue は、ずっと公開されたままになります。投稿する前に、次のものを取り除いてください。

- ペアリングコード
- OAuth トークン（`wuat_…`、`wurt_…`）、ローカルベアラートークン（`wu_…`）、コンソールキー
- Tailscale の認証キーと Cloudflare のトンネルトークン
- 公開 MCP URL と tailnet 名（`doctor` の `tailscale_permanent_mcp_url` の行も含む）
- パスに含まれるユーザー名（例：`C:\Users\<you>\…`）
- 個人的なウィンドウ、メッセージ、文書が写ったスクリーンショット

データフォルダー（既定では `%LOCALAPPDATA%\DeskUse`）、`config.json`、`oauth\store.json`、`tsnet_state` 内のファイルは、決して添付しないでください。シークレットとトークンが平文で保存されています。トークンやペアリングコードを誤って投稿してしまった場合は、投稿を削除してから、サーバーを止めて `oauth\store.json` を削除してください。これで、すべてのリモートクライアントがペアリングし直す必要があります（[アクセスの取り消し](../concepts/remote-auth.md#revoke-access)）。

## クライアントで動くかどうかを報告する

クライアント別のページはどれも、実際の実行が記録されるまで「未検証」としています。クライアント名とバージョン、DeskUse のバージョン、トランスポート、ツールモード、結果を書いた[クライアント互換性レポート](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml)が、ページを「検証済み」にするための材料になります。「動いた」という報告も、失敗の報告と同じくらい役に立ちます。[「未検証」の意味](../clients/index.md#what-untested-means)を参照してください。

Gemini アプリについては、どの段階で失敗したか（アプリの追加、認可ページ、最初のチャット、それ以降）と、その日時も書いてください。[Gemini アプリの報告に含める内容](./gemini-app-connection.md#what-to-include-in-a-report)を参照してください。

## 機能や翻訳を提案する

[機能リクエストフォーム](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml)を使ってください。提案する変更より先に、解決したい問題を書き、安全面にどう影響するかも書いてください。AI が確認なしでできることを増やす変更は、[セキュリティモデル](../concepts/security-model.md)に照らして検討します。

インターフェースの言語や翻訳の修正には、[翻訳フォーム](https://github.com/huuufu/deskuse/issues/new?template=translation.yml)を使ってください。コードで貢献する場合は、[CONTRIBUTING.md](https://github.com/huuufu/deskuse/blob/main/CONTRIBUTING.md) と[ソースからビルド](../guides/build-from-source.md)を読んでください。

## セキュリティ上の問題を非公開で報告する

セキュリティ上の問題について、公開の Issue、Discussion、プルリクエストを作らないでください。リポジトリの非公開フォームから報告します。

1. リポジトリの **Security** タブを開きます。
2. **Report a vulnerability** を選びます（[直接リンク](https://github.com/huuufu/deskuse/security/advisories/new)）。
3. 問題の内容、影響を受けるバージョン、Windows のビルド、使っていたトンネルモードとクライアント、再現手順を書きます。実際のトークン、ペアリングコード、公開 URL は取り除いてください。

セキュリティの報告を受け付けるのはこのフォームだけで、メールでは受け付けていません。フォームについては、GitHub の [Privately reporting a security vulnerability](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability) で説明されています。

**対象になるもの。** ペアリングコードなしでトークンを取得できる、トンネル経由でローカルコンソールに到達できる、AI がサーバー自身のポリシーやシークレットを変更できる、停止しても止まらない、といった問題が対象です。承認が無効なときに高リスクの操作を確認なしで実行するなど、設計どおりの動作は対象外です。対象範囲の全体は [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md#scope) にあり、[脅威モデル](../concepts/threat-model.md)でも同じ境界を説明しています。

**対応の目安。** プロジェクトは、報告から 7 日以内に受領を伝え、30 日以内に脆弱性として扱うかどうかを伝えることを目標にしています。公開は、報告から 90 日後まで、または修正版がそれより早くリリースされた場合はそのリリースまで待つようお願いしています。修正は最新のリリース系列（2.2.x）に対してのみ行います。

関連ページ：[トラブルシューティング](./troubleshooting.md) · [よくある質問](./faq.md) · [既知の制限](./known-limitations.md) · [ヘルプの概要](./index.md)
