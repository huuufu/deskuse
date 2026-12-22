---
title: "ハウツーガイド"
description: DeskUse の使い方ガイド。リモートアクセス、承認、バックグラウンドでの作業、レシピ、Office 文書、Chrome、自動起動、ソースからのビルドを手順ごとに説明します。
sidebar:
  label: 概要
  order: 0
---

ハウツーガイドは、特定の作業を行うための手順書です。どのガイドも、インストールが済んで動いている状態から始まり、結果を自分で確認できるところで終わります。まだクライアントを接続していない場合は、[クイックスタート](../start/quickstart.md)から始めてください。

## パソコンの外から接続する

- [リモートアクセス](./remote-access.md)：同梱の Tailscale Funnel サイドカーでサーバーに公開 HTTPS アドレスを割り当て、ペアリングコードでクライアントを承認します。
- [Cloudflare Tunnel](./cloudflare-tunnel.md)：Tailscale の代わりに `cloudflared` を使います。
- [Gemini スキル](./gemini-skill.md)：Gemini アプリ用の任意のスキル ZIP をビルドしてアップロードします。

## 制御を自分の手元に保つ

- [厳格承認モード](./strict-approvals.md)：高リスクの操作を、実行前に確認します。
- [ポリシーのカスタマイズ](./customize-policy.md)：`policy.yaml` を編集します。
- [VM で実行する](./run-in-a-vm.md)：AI が触れられる範囲に、実効性のある境界を設けます。

## アプリやファイルを扱う

- [バックグラウンドでの作業](./work-in-background.md)：AI に、あなたのウィンドウの後ろにあるウィンドウで作業させます。マウスとキーボードはあなたが使い続けられます。
- [レシピ](./recipes.md)：うまくいった手順に名前を付けて残し、別の値でもう一度実行します。
- [Office 文書](./office-documents.md)：Excel、Word、PDF、CSV ファイルを読み取り、`.xlsx` と `.docx` のファイルを新規作成します。
- [Chrome 拡張機能](./chrome-extension.md)：サインイン済みの普段の Chrome のタブで、マウスを動かさずに、AI にバックグラウンドで作業させます。
- [Chrome](./chrome-cdp.md)：リモートデバッグ用のポートを付けて自分で起動した Chrome のタブを使います。

## 実行とビルド

- [自動起動とトレイ](./autostart-and-tray.md)：Windows と一緒に起動し、トレイメニューを使います。
- [ソースからビルド](./build-from-source.md)：サーバーとサイドカーを自分でコンパイルします。
- [開発用インスタンス](./dev-instance.md)：普段使いのインスタンスの隣で、2 つ目のインスタンスを実行します。

各機能の背景にある考え方は[しくみと安全性](../concepts/index.md)を、正確な名前や既定値は[リファレンス](../reference/index.md)をご覧ください。
