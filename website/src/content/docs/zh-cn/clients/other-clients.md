---
title: "接入其他 MCP 客户端：stdio、Streamable HTTP 与 OAuth 通用配置"
description: "任意 MCP 客户端的通用配置：stdio 启动命令、Streamable HTTP 端点、OAuth 发现机制，以及本地 Bearer 令牌。"
sidebar:
  label: 其他任意 MCP 客户端
  order: 110
---

任何能启动本地程序的 MCP 客户端，都可以用命令 `C:\Tools\deskuse\deskuse.exe serve --stdio` 使用 DeskUse；支持 Streamable HTTP 和 OAuth 2.1 的客户端，则可以改用端点 `https://<name>.<tailnet>.ts.net/mcp`。

本页面向本站没有单独页面的客户端（例如 OpenCode），也面向自己编写客户端的人。`deskuse connect` 不支持这些客户端，需要你手动把服务器加进去。

:::note[状态：推导，未测试]
- **可信度：** 据文档和代码推导，未测试。以下内容全部来自服务器的源代码；还没有人用本站没有单独页面的客户端做过端到端测试。
- **格式：** `mcpServers` 配置块是大多数客户端通用的结构；具体用哪个文件、哪些键，以你所用客户端的文档为准。
- **最后核对：** 2026-12-03
- **协议文档：** [Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)（Model Context Protocol 网站）
:::

如果你试用了某个客户端，请[报告你的结果](./index.md#report-your-result)。

## stdio

| 设置 | 值 |
| --- | --- |
| 命令 | `C:\Tools\deskuse\deskuse.exe`（绝对路径；只写程序名，只有在它所在的文件夹已加入 `PATH` 时才能用） |
| 参数 | `serve`、`--stdio` |
| 消息 | JSON-RPC 2.0，在标准输入和标准输出上每行一条消息 |
| 日志 | 只输出到标准错误。级别由 `config.json` 中的 `log_level` 或环境变量 `RUST_LOG` 决定 |
| MCP 协议版本 | `2024-11-05`、`2025-03-26`（默认）、`2025-06-18`。请求其他任何版本时都会回退到 `2025-03-26` |

对于使用通用 `mcpServers` 结构的客户端，写成 JSON 是这样：

```json
{
  "mcpServers": {
    "deskuse": {
      "command": "C:\\Tools\\deskuse\\deskuse.exe",
      "args": ["serve", "--stdio"]
    }
  }
}
```

可选参数：

| 参数 | 位置 | 作用 |
| --- | --- | --- |
| `--full-tools` | `--stdio` 之后 | 列出 41 个工具（`deskuse` 加上 40 个细分工具），而不是只有 `deskuse`。见[工具参考](../reference/tools.md) |
| `--config <path>` | `serve` 之前 | 使用另一个 `config.json`。除非文件里另有设置，`policy.yaml` 和其他状态文件也会放在它所在的文件夹里 |
| `--strict-approvals` | `--stdio` 之后 | 开启审批：每次执行高风险操作之前，电脑上会弹出 Windows 对话框询问你。没有答复时，该操作在 60 秒后以 `APPROVAL_TIMEOUT` 失败 |
| `--no-native-dialog` | `--stdio` 之后 | 不显示 Windows 对话框。与 `--strict-approvals` 同时使用时，每个高风险操作到时间后都会被拒绝 |
| `--no-guards` | `--stdio` 之后 | 关闭紧急停止快捷键、你碰鼠标或键盘时的暂停，以及实时浮层。不建议使用 |

加上 `--config` 后，参数是这样的：

```json
{
  "args": ["--config", "C:\\Tools\\deskuse\\my-config.json", "serve", "--stdio"]
}
```

依赖 stdio 之前，请先读 [stdio 模式的限制](./index.md#limits-of-stdio-mode)：没有控制台，也没有托盘；恢复要在屏幕顶部的状态条里进行，审批询问要在 Windows 对话框中答复。完整的参数列表：[命令行参考](../reference/cli.md)。

## Streamable HTTP

以 HTTP 模式启动服务器（不带参数运行 `deskuse.exe`，或运行 `deskuse.exe serve`）。它默认监听 `http://127.0.0.1:18765`。默认的隧道模式 `auto` 还会启动一条隧道来提供公网 HTTPS 地址；如果电脑上已安装并正在运行 Tailscale 客户端，`auto` 会改用它并开启它的 Funnel。只在本机使用时，加上 `--tunnel none`。需要公网地址时，见[远程访问](../guides/remote-access.md)。

| 方法和路径 | 行为 |
| --- | --- |
| `POST /mcp` | MCP 端点。接受一条 JSON-RPC 消息或一个批量数组（`initialize` 不能放在批量数组里）。`initialize` 会返回 `Mcp-Session-Id` 响应头。通知返回 `202` |
| `GET /mcp` | 始终返回 `405 Method Not Allowed`。服务器不提供由服务器发起的 SSE 流，所以只支持 SSE 的客户端无法连接 |
| `HEAD /mcp` | 返回 `200` 和 `Mcp-Protocol-Version: 2025-03-26`（通过认证之后） |
| `DELETE /mcp` | 结束 `Mcp-Session-Id` 中指定的会话 |

响应为 `application/json`。只有当请求的 `Accept` 头列出了 `text/event-stream`，且既没有列出 `application/json` 也没有列出 `*/*` 时，服务器才会用只含单个事件的 `text/event-stream` 响应体作答。每个发往 `/mcp` 的请求都需要 Bearer 令牌，服务器会在读取请求体之前先检查它。详见 [HTTP 端点与 OAuth 参考](../reference/http-api.md)。

## OAuth

不带令牌发往 `/mcp` 的请求会收到 `401`，并附带：

```text
WWW-Authenticate: Bearer resource_metadata="https://<name>.<tailnet>.ts.net/.well-known/oauth-protected-resource/mcp"
```

| 步骤 | 服务器提供什么 |
| --- | --- |
| 发现 | 受保护资源元数据（RFC 9728）位于 `/.well-known/oauth-protected-resource` 和 `/.well-known/oauth-protected-resource/mcp`。授权服务器元数据（RFC 8414）位于 `/.well-known/oauth-authorization-server`，`openid-configuration` 路径下也有 |
| 注册 | 动态客户端注册（Dynamic Client Registration，RFC 7591），位于 `POST /oauth/register`，开放注册，有速率限制。**不支持 Client ID Metadata Documents**：客户端必须先注册，否则 `GET /oauth/authorize` 会返回 `400` 和一个错误页面（“这个连接请求没有被接受”），页面上显示的是 `unknown or unregistered client_id`，而不是授权页面 |
| 重定向 URI | `https://` 地址，或 `127.0.0.1`、`localhost`、`::1` 上的 `http://` 地址。与注册值做精确比较，端口也包括在内 |
| 授权 | `GET /oauth/authorize`，使用 `response_type=code` 和 PKCE `S256`（必需）。用户输入电脑上显示的 6 位配对码；配对码 10 分钟内有效，只能用一次 |
| 令牌 | `POST /oauth/token`，授权类型为 `authorization_code` 和 `refresh_token`。客户端认证方式为 `none`、`client_secret_post` 或 `client_secret_basic` |
| 有效期 | 访问令牌 12 小时。刷新令牌 30 天，只能用一次：每次刷新都会返回一个新的刷新令牌，并撤销旧的 |
| 撤销 | `POST /oauth/revoke` |

作用域（`mcp:desktop`、`mcp:system`、`mcp:tools`）虽然会公布，但并不强制执行：任何有效令牌都能调用所有工具。令牌以未加密的形式保存在数据目录中。完整流程及其限制见[远程认证](../concepts/remote-auth.md)。

对于无法注册的客户端，`config.json` 里有一个静态客户端（`auth.static_client_id` 和 `auth.static_client_secret`），但它的重定向 URI 固定为 `https://gemini.google.com` 和 `http://127.0.0.1`，所以适用的客户端很少。

## 不经隧道的本地 HTTP

同一台电脑上的客户端可以用一个固定的 Bearer 令牌（而不是 OAuth）调用 `http://127.0.0.1:18765/mcp`：

1. 不开隧道启动服务器：`C:\Tools\deskuse\deskuse.exe serve --tunnel none`。
2. 打开 `%LOCALAPPDATA%\DeskUse\config.json`，复制 `auth.local_bearer_token` 的值（以 `wu_` 开头）。
3. 在客户端中配置地址 `http://127.0.0.1:18765/mcp` 和请求头 `Authorization: Bearer <local_bearer_token>`。

只有直接的环回连接才接受这个令牌：来自 `127.0.0.1`、`localhost` 或 `::1`，`Host` 头为环回地址，并且没有 `X-Forwarded-For` 之类的代理头。经过随包附带的 Tailscale 边车程序时，它不起作用；经过其他隧道时是否同样会被拒绝，尚未测试（[详情](../guides/remote-access.md#what-gets-exposed)）。

与 stdio 不同，这种模式有控制台和托盘，所以你也可以在那里恢复 AI 控制、答复审批提示、查看 AI 在做什么，以及更改设置。令牌以明文保存，在你的 Windows 账户下运行的任何程序都能读取它并调用服务器。见[安全模型](../concepts/security-model.md)。

## 客户端必须支持什么

- **stdio：** 能带参数启动一个程序，并通过标准输入和标准输出交换按换行分隔的 JSON-RPC 消息。或者支持基于 `POST` 的 **Streamable HTTP**；只支持 SSE 的客户端无法使用。
- **远程使用时：** 支持带 PKCE `S256` 的 OAuth 2.1 授权码流程、动态客户端注册，以及一个让用户在浏览器里输入配对码的步骤。
- **工具结果中的图片：** 观测会以 MCP `image` 项返回一张截图（默认为 JPEG），旁边还有一个文本项，内含带编号的元素列表。丢弃图片的客户端仍能拿到文本。
- **工具：** 默认只有一个工具 `deskuse`，带一个 `action` 参数。服务器不发送资源（resources）、提示（prompts），也不发送进度通知。

## 报告你的结果

请附上客户端名称和版本，[报告你的结果](./index.md#report-your-result)，这样它就能有自己的页面。

相关页面：[全部客户端](./index.md) · [命令行参考](../reference/cli.md) · [远程访问](../guides/remote-access.md)
