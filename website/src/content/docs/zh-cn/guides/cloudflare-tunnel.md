---
title: "用 Cloudflare Tunnel 代替 Tailscale"
description: "用 Cloudflare Tunnel 发布 MCP 服务器 DeskUse：测试用快速隧道、自有域名上的命名隧道，及对 OAuth 客户端的影响。"
sidebar:
  label: Cloudflare Tunnel
  order: 70
---

要通过 Cloudflare 而不是 Tailscale 发布 DeskUse，可以用 `--tunnel quick` 启动它，获得一个临时的 `trycloudflare.com` 测试地址；或者在 `config.json` 中设置 Cloudflare 命名隧道的令牌，在你自己的域名上提供服务。

DeskUse 是独立项目，与 Cloudflare 和 Google 均无关联。如果你想配合 Gemini 应用使用，请先确认你的账号[可以添加自定义应用](../clients/gemini-app.md#who-can-use-this-today)（Google 目前要求年满 18 岁、身在美国、使用个人账号、开启 History（历史记录）并使用英语）。

两种模式都需要 Cloudflare 的 `cloudflared.exe`，它不包含在 DeskUse 的下载包中。服务器会先在 `config.json` 的 `tunnel.cloudflared_path` 处查找，然后依次查找 `C:\Program Files (x86)\cloudflared\`、`C:\Program Files\cloudflared\` 和 `PATH`。[远程访问](./remote-access.md)中关于暴露内容、配对码和限制的说明，在这里同样适用。

:::danger[这是你电脑的公网入口]
完成配对的人可以使用服务器的所有操作，而且审批提示默认关闭。请先阅读[远程访问](./remote-access.md#what-gets-exposed)和[安全模型](../concepts/security-model.md)。
:::

## 选择模式

| | 快速隧道 | 命名隧道 |
|---|---|---|
| Cloudflare 账号 | 不需要 | 需要，并且域名已添加到 Cloudflare |
| 地址 | `https://<random>.trycloudflare.com/mcp` | `https://<your hostname>/mcp` |
| 重启后的地址 | **每次都会变** | 保持不变 |
| 适用于 | 测试 | 日常使用 |

Cloudflare 的 [Quick Tunnels 页面](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/)（2026-12-03 查阅）说明，快速隧道用于测试和开发，最多允许 200 个同时进行中的请求，不支持 Server-Sent Events，也没有可用性保证。服务器用普通 JSON 响应 MCP 请求，不需要 Server-Sent Events。

**Cloudflare 能看到什么。** 两种模式下，请求都会经过 Cloudflare 的网络，而且 Cloudflare 的文档说，它会在转发给源站的请求中加入自己的 HTTP 头。与 Tailscale 对 Funnel 的说明不同，Cloudflare 的隧道概述没有说它的服务器无法读取流量；我们无法确认 TLS 在哪里终止。请按 Cloudflare 能看到请求内容来做打算，其中包括访问令牌，以及你在授权页面输入的配对码。

## 快速隧道

1. 按照 Cloudflare 的文档（[Quick Tunnels 页面](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/trycloudflare/)上有链接）安装 `cloudflared`。
2. 启动服务器：

   ```powershell
   C:\Tools\deskuse\deskuse.exe serve --tunnel quick --open-ui
   ```

   服务器会运行 `cloudflared tunnel --no-autoupdate --protocol http2 --url http://127.0.0.1:18765`，使用数据目录中它自己的 `cf_quick_home` 文件夹，并从 cloudflared 的输出中读取地址。
3. 从控制台或终端复制 MCP URL。控制台的**连接**视图会在 URL 上方显示**互联网（临时地址）**，托盘图标的提示文字也会显示**临时公网地址**。
4. 把它添加到你的客户端，并用 6 位配对码完成配对。

下次启动时地址会不同。保存了旧地址的客户端会失效：在 Gemini 应用中，你需要删除这个自定义应用，添加新的 URL，然后重新配对。

如果 `auto` 模式（默认模式）既没找到 Tailscale 客户端也没找到边车程序，但找到了 `cloudflared.exe`，它也会退而使用快速隧道（见 [`auto` 如何选择隧道](./remote-access.md#how-auto-chooses-a-tunnel)）。在这样的电脑上，不加 `--tunnel`、使用默认设置启动的服务器会立即可以从互联网访问，不需要账号，也不需要登录；这时保护它的就是 OAuth 和配对码。

## 在自己的域名上使用命名隧道

隧道由你在 Cloudflare 中创建，DeskUse 用该隧道的令牌运行 `cloudflared`。

1. 在 Cloudflare 控制面板中，进入 **Networking** > **Tunnels**，创建一个隧道。Cloudflare 要求你的域名已经添加到 Cloudflare。
2. 打开该隧道的 **Routes** 选项卡，选择 **Add route** > **Published application**，输入子域名，选择你的域名，并把服务 URL 设为 `http://127.0.0.1:18765`（或你的 `server.port`）。
3. 复制隧道令牌。Cloudflare 的[隧道权限页面](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/remote-tunnel-permissions/)说明了在哪里找：它就是连接器安装命令中那段很长的 `eyJ…` 值。把这条命令复制到文本编辑器中，再从中取出令牌。**不要运行这条安装命令**；DeskUse 会自己启动 `cloudflared`。
4. 停止 DeskUse，打开 `config.json`（默认是 `%LOCALAPPDATA%\DeskUse\config.json`），在 `tunnel` 部分设置这些键：

   ```json title="config.json (tunnel section only)"
   {
     "tunnel": {
       "enabled": true,
       "mode": "named",
       "named_tunnel_token": "<token>",
       "public_hostname": "<subdomain>.<your-domain>"
     }
   }
   ```

   请修改现有的键，不要替换整个文件。`config.json` 只在启动时读取。`config` 命令可以设置模式（`config --tunnel-mode named`），但没有设置令牌或主机名的选项。
5. 启动服务器。它会运行 `cloudflared tunnel --no-autoupdate run --token <token>`，并把 `https://<public_hostname>/mcp` 显示为 MCP URL。

需要知道的几点：

- **显示的地址不会被检查。** 你在 `public_hostname` 中填什么，服务器就显示什么。如果它和你在 Cloudflare 中创建的路由不一致，客户端拿到的就是错误的地址。请从另一个网络访问 `https://<your hostname>/health` 来检查。
- **`auto` 优先使用命名隧道。** `config.json` 中有令牌时，`auto` 模式会先用它，排在所有 Tailscale 选项之前。
- **令牌就是凭据。** Cloudflare 说，任何拿到令牌的人都可以运行这个隧道。令牌以明文保存在 `config.json` 中，并通过命令行传给 `cloudflared`，电脑上的其他程序可以读到它。如果令牌泄露，请在控制面板中刷新它，并更新 `config.json`。
- **关闭方法：** 只关这一次用 `serve --tunnel none`，永久关闭用 `config --tunnel-mode none`。令牌仍留在 `config.json` 中；请同时清空 `named_tunnel_token`，否则 `auto` 会再次启动命名隧道。

## 使用你自己的反向代理

如果你运行自己的隧道或反向代理（例如作为 Windows 服务运行的 `cloudflared`），请不带隧道启动 DeskUse，并告诉它自己的公网地址：

```powershell
C:\Tools\deskuse\deskuse.exe config --tunnel-mode none
C:\Tools\deskuse\deskuse.exe config --public-base-url https://<your hostname>
```

服务器根据每个请求的 `X-Forwarded-Host`（或 `Host`）和 `X-Forwarded-Proto` 头生成 OAuth 元数据。只有当请求带着本地主机名到达时，才会使用 `server.public_base_url`。所以代理必须把公网主机名传递下去，否则客户端会被引到错误的地址。

:::caution[让控制台只限本机访问]
本地控制台及其 API 只接受同时满足以下条件的请求：来自环回连接，不带 `X-Forwarded-Host`、`X-Forwarded-For`、`X-Forwarded-Proto`、`CF-Connecting-IP` 或 `Forwarded` 中的任何一个头，并且 `Host` 是环回地址。`/mcp` 是否接受 `local_bearer_token`，也取决于同一项检查。Cloudflare 的文档说明，它会在发往源站的请求中加入 `CF-Connecting-IP` 和 `X-Forwarded-For`（[Cloudflare HTTP headers](https://developers.cloudflare.com/fundamentals/reference/http-headers/)）；如果隧道流量也是如此，这些请求就过不了检查，这正是预期的效果。那个页面没有专门提到隧道，我们也没有通过隧道测试过。如果代理去掉了所有这些头，并把 `Host` 改写为 `127.0.0.1`，控制台和本地 Bearer 令牌就会暴露在互联网上。不要这样配置代理；如果你的代理允许选择，干脆不要转发控制台的路径（`/`、`/ui`、`/api/local/`）。
:::

这种配置还没有用任何代理测试过。

## 对 OAuth 客户端有什么影响

- **新地址，重新设置。** 客户端会保存你给它的地址。地址一变（快速隧道每次启动都会变），就要用新 URL 把服务器重新添加到客户端；客户端随后会重新注册，你也要重新配对。之前签发的令牌在过期或被你[撤销](../concepts/remote-auth.md#revoke-access)之前一直有效，与地址无关。
- **按客户端计算的速率限制**使用 `X-Forwarded-For` 的最后一项。按照 Cloudflare 的请求头文档，在 Cloudflare 后面，这一项是 Cloudflare 看到的访问者地址（未测试）。
- **主机名。** 以 `.trycloudflare.com` 结尾的主机始终报告为 `https`。对于你自己的域名，服务器使用 `X-Forwarded-Proto`，缺失时假定为 `https`。
- **Gemini 应用**没有说明它接受哪些主机名；见[使用 Gemini 应用](../clients/gemini-app.md)。

相关页面：[用 Tailscale 远程访问](./remote-access.md) · [远程认证](../concepts/remote-auth.md) · [配置参考](../reference/config.md) · [操作指南](./index.md)
