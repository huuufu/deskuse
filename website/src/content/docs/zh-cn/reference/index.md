---
title: "参考文档"
description: "DeskUse 参考文档：deskuse 工具与 41 个工具列表、命令行、config.json、策略文件、HTTP 端点和错误码。"
sidebar:
  label: "概览"
  order: 0
---

参考文档列出每一个工具、命令行参数、配置键和策略设置，写明确切的名称、默认值和限制。

下面这些参考页面只提供英文版。

| 页面 | 内容 |
| --- | --- |
| [工具](./tools.md) | 统一工具 `deskuse` 及其操作，以及 `--full-tools` 列出的 41 个工具 |
| [命令行](./cli.md) | `deskuse [--config <path>] [--lang <tag>] [command]` 及所有参数 |
| [配置](./config.md) | `config.json` 的所有键和数据目录结构 |
| [策略](./policy.md) | `policy.yaml`、策略级别和始终拒绝的规则 |
| [HTTP API](./http-api.md) | MCP 端点、OAuth 端点和本地控制台 API |
| [错误码](./error-codes.md) | 工具调用可能返回的所有错误码 |

## 速览

| 主题 | 要点 |
| --- | --- |
| 工具 | 默认只有一个工具 `deskuse`。`--full-tools` 列出 41 个：`deskuse`，外加 20 个桌面工具、5 个 Shell 和进程工具、5 个文件工具、6 个文档工具和 4 个浏览器工具。 |
| 命令 | `serve`、`connect`、`autostart`、`guest-agent`、`doctor`、`benchmark`、`build-skill`、`tools`、`config`，以及用于 Chrome 扩展的 `chrome-install`、`chrome-uninstall` 和 `chrome-status`。不带命令时等同于 `serve --open-ui`。 |
| 配置 | `%LOCALAPPDATA%\DeskUse\config.json`，首次启动时创建。`serve` 的参数只在本次运行中覆盖其中的设置。 |
| 策略 | 同一目录下的 `policy.yaml`。修改后无需重启即可生效。所有语言共用一份默认策略；新版本不会更新已有的文件。 |
| 界面语言 | 英文、日文或简体中文，取自 `--lang`、`DESKUSE_LANG`、`config.json` 中的 `language`，或 Windows 显示语言。服务器发给模型的内容始终是英文。 |
| 网络 | 默认监听 `127.0.0.1:18765`。MCP 端点是 `/mcp`。 |

## 检查安装

```powershell
deskuse.exe --version
deskuse.exe doctor
deskuse.exe tools
```

`doctor` 输出一份 JSON 报告（界面语言、显示器、OCR 是否可用、隧道辅助程序、Chrome 是否可连接），不会改动任何东西。`tools` 输出当前配置下的工具列表。
