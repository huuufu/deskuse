---
title: "リファレンス"
description: "DeskUse のリファレンス。deskuse ツールと 41 個のツール一覧、コマンドライン、config.json、ポリシーファイル、HTTP エンドポイント、エラーコードを扱います。"
sidebar:
  label: 概要
  order: 0
---

リファレンスでは、すべてのツール、コマンドラインのフラグ、設定キー、ポリシーの設定を、正確な名前、既定値、制限とともに一覧にしています。

この概要ページ以外のリファレンスページは、英語で提供しています。

| ページ | 内容 |
| --- | --- |
| [ツール](./tools.md) | 統合ツール `deskuse` とそのアクション、`--full-tools` で一覧表示される 41 個のツール |
| [コマンドライン](./cli.md) | `deskuse [--config <path>] [--lang <tag>] [command]` とすべてのフラグ |
| [設定](./config.md) | `config.json` のすべてのキーと、データフォルダーの構成 |
| [ポリシー](./policy.md) | `policy.yaml`、ポリシーレベル、常に拒否するルール |
| [HTTP API](./http-api.md) | MCP エンドポイント、OAuth のエンドポイント、ローカルコンソールの API |
| [エラーコード](./error-codes.md) | ツールの呼び出しが返す可能性のあるすべてのエラーコード |

## 要点

| 項目 | 主な事実 |
| --- | --- |
| ツール | 既定では統合ツール `deskuse` の 1 つだけ。`--full-tools` では 41 個：`deskuse` に加えて、デスクトップ 20 個、シェルとプロセス 5 個、ファイル 5 個、文書 6 個、ブラウザー 4 個。 |
| コマンド | `serve`、`connect`、`autostart`、`guest-agent`、`doctor`、`benchmark`、`build-skill`、`tools`、`config`。Chrome 拡張機能用に `chrome-install`、`chrome-uninstall`、`chrome-status`。コマンドを指定しない場合は `serve --open-ui` と同じ。 |
| 設定 | `%LOCALAPPDATA%\DeskUse\config.json`。初回の起動時に作成される。`serve` のフラグは、その回の実行に限ってこれより優先される。 |
| ポリシー | 同じフォルダーにある `policy.yaml`。編集内容は再起動しなくても反映される。既定の内容はどの言語でも同じ。既存のファイルは、新しいバージョンにしても更新されない。 |
| UI の言語 | 英語、日本語、簡体字中国語のいずれか。`--lang`、`DESKUSE_LANG`、`config.json` の `language`、または Windows の表示言語で決まる。サーバーがモデルに送る内容は常に英語。 |
| ネットワーク | 既定では `127.0.0.1:18765` で待ち受ける。MCP エンドポイントは `/mcp`。 |

## インストールを確認する

```powershell
deskuse.exe --version
deskuse.exe doctor
deskuse.exe tools
```

`doctor` は JSON のレポート（UI の言語、モニター、OCR を使えるかどうか、トンネル用のヘルパー、Chrome に到達できるかどうか）を出力し、何も変更しません。`tools` は、現在の設定でのツール一覧を出力します。
