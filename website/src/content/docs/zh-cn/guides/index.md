---
title: "操作指南"
description: "DeskUse 的任务型教程：远程访问、审批、在后台工作、配方、Office 文档、Chrome、开机自启动和从源码构建。"
sidebar:
  label: 概览
  order: 0
---

操作指南以任务为中心：每篇都从一套能正常工作的安装开始，以一个你可以检查的结果结束。如果你还没有连接客户端，请先看[快速开始](../start/quickstart.md)。

## 从电脑外部连接

- [远程访问](./remote-access.md)：通过随包附带的 Tailscale Funnel 边车程序为服务器提供公网 HTTPS 地址，并用配对码批准客户端。
- [Cloudflare Tunnel](./cloudflare-tunnel.md)：用 `cloudflared` 代替 Tailscale。
- [Gemini 技能](./gemini-skill.md)：为 Gemini 应用构建并上传可选的技能 ZIP。

## 保持控制权

- [严格审批模式](./strict-approvals.md)：高风险操作执行前先经你确认。
- [自定义策略](./customize-policy.md)：编辑 `policy.yaml`。
- [在虚拟机中运行](./run-in-a-vm.md)：给 AI 能触及的范围加上真正的边界。

## 处理应用和文件

- [在后台工作](./work-in-background.md)：让 AI 操作你窗口后面的窗口，鼠标和键盘仍归你使用。
- [配方](./recipes.md)：用一个名称保存有效的步骤，再换上别的值重新运行。
- [Office 文档](./office-documents.md)：读取 Excel、Word、PDF 和 CSV 文件，并新建 `.xlsx` 和 `.docx` 文件。
- [Chrome 扩展](./chrome-extension.md)：让 AI 在你自己已登录的 Chrome 的标签页里工作，在后台进行，不动你的鼠标。
- [Chrome](./chrome-cdp.md)：使用你用远程调试端口启动的 Chrome 中的标签页。

## 运行和构建

- [开机自启动和托盘](./autostart-and-tray.md)：随 Windows 启动，并使用托盘菜单。
- [从源码构建](./build-from-source.md)：自己编译服务器和边车程序。
- [开发实例](./dev-instance.md)：在日常使用的实例旁边再运行一个实例。

想了解这些功能背后的原理，请读[核心概念](../concepts/index.md)；要查确切的名称和默认值，请看[参考文档](../reference/index.md)。
