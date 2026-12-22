---
title: "入门指南"
description: "在 Windows 11 上安装 DeskUse，启动 MCP 服务器，连上第一个 AI 客户端：本机走 stdio，远程走 HTTPS。"
sidebar:
  label: "概览"
  order: 0
---

DeskUse 是面向 Windows 11 的 MCP 服务器（Windows 10 未测试）：你只需运行一个程序 `deskuse.exe`，支持 MCP（AI 客户端调用工具所用的协议）的 AI 客户端就能看到你的屏幕并操作你的电脑。

## 从哪里开始

| 如果你想 | 请读 |
| --- | --- |
| 了解它是什么、适不适合你 | [DeskUse 是什么？](./introduction.md) |
| 在同一台电脑上连接编程智能体 | [快速开始](./quickstart.md) |
| 查看安装的全部细节，包括 SmartScreen 警告 | [安装](./install.md) |
| 连上之后，先试几条安全的提示词 | [第一次使用](./first-task.md) |

## 简要步骤

1. **获取程序。** 从 GitHub 下载最新发布包并解压。请把文件放在一起：`deskuse.exe` 旁边的 `deskuse-tsfunnel.exe` 是提供远程 HTTPS 地址的辅助程序。
2. **连接客户端。**
   - *在同一台电脑上*（例如 Claude Code、Cursor 或 Codex）：运行 `C:\Tools\deskuse\deskuse.exe connect`。它会列出找到的 AI 客户端；再运行例如 `connect cursor`，就能把 DeskUse 加进其中一个。重新启动这个客户端，之后它会自己启动 DeskUse。不需要账号，也不需要隧道。
   - *从云端应用*（例如 Gemini 网页版）：运行 `deskuse.exe`，把本地控制台里显示的 MCP 地址粘贴到应用中，再在授权页面输入 6 位配对码。详见[远程访问](../guides/remote-access.md)。
3. **先跑一条不会造成影响的提示词**，比如“列出我打开的窗口，不要点击任何东西。”

不需要 Python、Node.js 或其他运行时。远程方式需要一个 Tailscale 账号。

## 开始第一个任务之前，先了解默认行为

:::caution[审批默认关闭]
默认情况下，策略判定为高风险的操作会**无需确认直接执行**。启动服务器时加上 `--strict-approvals`，这些操作就会先在 Windows 对话框或控制台中等你确认；60 秒内没有答复则拒绝。始终拒绝的规则和紧急停止在两种模式下都有效。详见[安全模型](../concepts/security-model.md)。
:::

- **紧急停止：** 按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。控制台和托盘菜单也能做到。
- **打断：** AI 正在操作时，你动一下鼠标或键盘，它就会让出控制权。你无输入满 10 秒后，或者你按下屏幕顶部状态条里的**恢复**后，它再继续。
- **默认只有一个工具：** 客户端只看到一个名为 `deskuse` 的工具。加上 `--full-tools` 后，客户端会看到 41 个工具：`deskuse` 加上 40 个细分工具。
