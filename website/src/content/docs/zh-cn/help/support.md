---
title: "获取帮助与反馈问题"
description: "DeskUse 的提问渠道、如何提交有用的 bug 报告，以及如何私下报告安全问题。"
sidebar:
  label: "获取帮助"
  order: 60
---

提问请到 GitHub Discussions，报告 bug 和客户端测试结果请用 issue 表单；安全问题只能通过仓库私密的“Report a vulnerability”表单报告，绝不要发在公开 issue 里。

DeskUse 是一个只有一名维护者的小项目。没有付费支持，回复时间只能尽力而为。

## 去哪里

| 你想 | 去这里 |
| --- | --- |
| 问怎么配置或怎么使用某项功能 | [GitHub Discussions](https://github.com/huuufu/deskuse/discussions) |
| 报告 bug | [Bug 报告表单](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml) |
| 反馈某个 AI 客户端能用还是不能用 | [客户端兼容性表单](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml) |
| 建议新功能 | [功能请求表单](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml) |
| 申请支持某种语言，或修正翻译 | [翻译表单](https://github.com/huuufu/deskuse/issues/new?template=translation.yml) |
| 报告安全漏洞 | 私下通过 [Report a vulnerability](https://github.com/huuufu/deskuse/security/advisories/new) 报告。见[下文](#report-a-security-problem-privately)。 |

空白 issue 已关闭：每个 issue 都要从其中一个表单开始。

## 提问之前

1. 运行 `doctor` 并保存它的输出：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   它会输出一份 JSON 报告，不改动任何东西。
2. 在[故障排查](./troubleshooting.md)和[错误码参考](../reference/error-codes.md)中查找确切的报错信息。
3. 看一看[已知限制](./known-limitations.md)和[常见问题](./faq.md)。有些行为是文档里写明的不足，而不是故障。
4. 搜索已有的 issue 和讨论。

## 提交有用的 bug 报告

[Bug 报告表单](https://github.com/huuufu/deskuse/issues/new?template=bug_report.yml)会要求填写以下内容。请提前准备好：

| 字段 | 从哪里获取 |
| --- | --- |
| DeskUse 版本 | `deskuse.exe --version` |
| Windows 版本和内部版本号 | 运行 `winver` |
| MCP 客户端 | 客户端名称和版本，例如 Claude Code 或 Gemini 应用 |
| 传输方式 | stdio、本机 HTTP，或经隧道的 HTTP |
| 隧道模式 | `auto`（默认）、`tsnet`、`tailscale`、`quick`、`named` 或 `none` |
| 审批模式 | 默认（无提示）或 `--strict-approvals` |
| 发生了什么 | 确切的报错文字，包括错误码，例如 `FOCUS_FAILED: …` |
| 复现步骤 | 你让 AI 做了什么、它调用了什么，可从客户端的工具日志中获取 |
| `doctor` 输出 | 上一步得到的 JSON，需先清理（见下一节） |
| 命令行窗口输出或日志 | 见下文 |

**日志在哪里。** 服务器自身的日志不写入文件。HTTP 模式下，数据目录中的 `logs\mcp-http.log` 会为客户端发往 MCP 和 OAuth 端点的每个请求记一行，并记下返回的状态码（不含参数、结果和令牌），客户端报告连接中断时可以用它核对。要看服务器的日志行，用 `start-deskuse.bat` 或从命令行窗口启动服务器，就能看到启动横幅和日志行。stdio 模式下，日志输出到标准错误，由 AI 客户端收集；每个[客户端页面](../clients/index.md)都写明了在哪里查看。

## 先删除隐私数据

公开 issue 会永远公开。发帖之前，请删除：

- 配对码；
- OAuth 令牌（`wuat_…`、`wurt_…`）、本地 Bearer 令牌（`wu_…`）和控制台密钥；
- Tailscale 认证密钥和 Cloudflare 隧道令牌；
- 你的公网 MCP 地址和 tailnet 名称，包括 `doctor` 输出中的 `tailscale_permanent_mcp_url` 一行；
- 路径中的用户名，例如 `C:\Users\<you>\…`；
- 显示了私密窗口、消息或文档的截图。

绝不要附上数据目录（默认为 `%LOCALAPPDATA%\DeskUse`）、`config.json`、`oauth\store.json` 或 `tsnet_state` 里的任何东西。它们以明文保存着你的密钥和令牌。如果不小心发出了令牌或配对码，请删除帖子，然后停止服务器并删除 `oauth\store.json`，让所有远程客户端都必须重新配对（[撤销访问权限](../concepts/remote-auth.md#revoke-access)）。

## 反馈客户端能不能用

在有人记录下一次实际运行之前，每个客户端页面都标为“未测试”。页面要变成“已测试”，靠的就是一份[客户端兼容性报告](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml)，其中写明客户端名称和版本、DeskUse 版本、传输方式、工具模式和结果。“能用”的报告和失败报告同样有用。见[“未测试”是什么意思](../clients/index.md#what-untested-means)。

如果是 Gemini 应用，还请说明哪一步失败了（添加应用、授权页面、第一次对话，还是之后）以及发生的时间。见 [Gemini 应用的报告应包含什么](./gemini-app-connection.md#what-to-include-in-a-report)。

## 建议新功能或翻译

请使用[功能请求表单](https://github.com/huuufu/deskuse/issues/new?template=feature_request.yml)。先描述你想解决的问题，再说你建议的改动，并说明它对安全有什么影响：任何让 AI 能无需确认直接执行更多操作的改动，都会对照[安全模型](../concepts/security-model.md)来权衡。

界面语言和翻译修正请使用[翻译表单](https://github.com/huuufu/deskuse/issues/new?template=translation.yml)。想贡献代码，请阅读 [CONTRIBUTING.md](https://github.com/huuufu/deskuse/blob/main/CONTRIBUTING.md) 和[从源码构建](../guides/build-from-source.md)。

## 私下报告安全问题

不要为安全问题开公开的 issue、讨论或拉取请求。请通过仓库的私密表单报告：

1. 打开仓库的 **Security** 选项卡。
2. 选择 **Report a vulnerability**（[直达链接](https://github.com/huuufu/deskuse/security/advisories/new)）。
3. 描述问题、受影响的版本、你的 Windows 内部版本号、使用的隧道模式和客户端，以及复现步骤。删除真实的令牌、配对码和公网地址。

这个表单是报告安全问题的唯一渠道；项目不通过电子邮件接收安全报告。GitHub 在 [Privately reporting a security vulnerability](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability) 中介绍了这个表单。

**哪些算安全问题。** 不输入配对码就拿到令牌、通过隧道访问到本地控制台、AI 改动服务器自己的策略或密钥、停止后并没有真正停下，这些都在范围内。软件按设计执行的行为不在范围内，例如审批关闭时无需确认直接执行高风险操作。完整范围见 [SECURITY.md](https://github.com/huuufu/deskuse/blob/main/SECURITY.md#scope)；[威胁模型](../concepts/threat-model.md)说明了同样的边界。

**之后会怎样。** 项目力争在 7 天内确认收到报告，并在 30 天内答复是否将其认定为漏洞。项目请求在公开披露前，从报告之日起留出 90 天；如果修复版本更早发布，则到修复版本发布为止。修复只针对最新的发布版本线（2.0.x）。

相关页面：[故障排查](./troubleshooting.md) · [常见问题](./faq.md) · [已知限制](./known-limitations.md) · [帮助概览](./index.md)
