---
title: "远程访问：用 Tailscale Funnel 内网穿透，获得公网 HTTPS 地址"
description: "让本地 MCP 服务器可从公网访问：用 Tailscale Funnel 开通 HTTPS 地址，供云端应用连接；含登录、配对码和关闭方法。"
sidebar:
  label: 远程访问
  order: 10
---

要让 Gemini 应用这类云端应用访问你的电脑，请用随包附带的 Tailscale Funnel 边车程序启动 DeskUse，登录一次 Tailscale、开启一次 Funnel，然后把程序输出的 `https://<name>.<tailnet>.ts.net/mcp` 地址交给该应用。

:::danger[你正在把电脑的远程控制入口放到互联网上]
这个地址是公开的。保护它的是 OAuth 加上只显示在你电脑上的 6 位配对码，以及速率限制。完成配对的客户端可以调用服务器的所有操作，而且**审批提示默认关闭**。如果你希望高风险操作先经你确认，请加上 `--strict-approvals` 启动（[方法](./strict-approvals.md)）；开始之前，请先阅读[关闭远程访问](#turn-it-off)。
:::

## 什么时候需要它

只有 AI 客户端运行在你的电脑之外时才需要，例如 Gemini 应用或 claude.ai，它们从厂商的服务器发起连接。Google 目前只允许年满 18 岁、身在美国、使用个人 Google 账号、开启了 History（历史记录）并使用英语的用户在 Gemini 应用中添加自定义应用；为它搭建隧道之前，请先确认[谁能使用](../clients/gemini-app.md#who-can-use-this-today)。运行在同一台电脑上的客户端（Claude Code、Cursor、Codex、VS Code）可以通过 stdio 启动服务器，不需要网络、账号或隧道，见[快速开始](../start/quickstart.md)；`serve --stdio` 不会启动 HTTP 服务器，也不会开启隧道。

你自己启动、但没有加 `--tunnel` 的服务器（双击、启动器、开机自启动、不带参数的 `serve`）会使用已保存的隧道模式，默认是 `auto`，而 `auto` 可能把这个端点放到互联网上：如果有正在运行的 Tailscale 客户端，它会立即开启该客户端的 Funnel；如果程序旁边有 `deskuse-tsfunnel.exe`（发布文件夹里就是这样），它会启动随包附带的边车程序，你登录 Tailscale 并批准 Funnel 后，地址就会生效；否则，如果安装了 `cloudflared.exe`，它会开一条 Cloudflare 快速隧道（[`auto` 如何选择](#how-auto-chooses-a-tunnel)）。如果你从不使用远程客户端，请用 `--tunnel none` 启动服务器，或者[永久关闭隧道](#turn-it-off)。

## 哪些内容会暴露

服务器只监听 `127.0.0.1:18765`。隧道把公网的 HTTPS 请求转发给它。互联网上的人能访问到的是这些：

| 路径 | 能否经隧道访问 | 由什么保护 |
|---|---|---|
| `/mcp` | 能 | OAuth 访问令牌。没有令牌时返回 `401`。 |
| `/.well-known/oauth-protected-resource`、`/.well-known/oauth-authorization-server` 及其变体 | 能 | 无；这些元数据按设计就是公开的。 |
| `/oauth/register` | 能 | 无；任何人都可以注册客户端。每分钟最多 20 次注册。 |
| `/oauth/authorize` | 能 | 授权页面。批准需要当前的配对码。 |
| `/oauth/token`、`/oauth/revoke` | 能 | 客户端认证和 PKCE。 |
| `/health` | 能 | 无。它会显示版本、引擎状态、隔离模式、公网 URL、隧道提供方和工具数量。 |
| `/ui`、`/api/local/*`（本地控制台） | 经随包附带的边车程序访问时以 `403` 拒绝；经已安装的 Tailscale 客户端或 Cloudflare 隧道访问时未测试（见下文） | 只接受来自本机的请求：环回连接、不带任何常见的代理头、`Host` 为环回地址。 |

服务器会拒绝所有带代理头（`X-Forwarded-Host`、`X-Forwarded-For`、`X-Forwarded-Proto`、`CF-Connecting-IP` 或 `Forwarded`）或不是来自环回连接的控制台请求。随包附带的边车程序会把 `Host` 设为公开的 `*.ts.net` 名称，并给转发的每个请求加上 `X-Forwarded-Host` 和 `X-Forwarded-Proto`，因此隧道流量过不了控制台检查，这正是预期的效果。这个结论是从两个程序的代码推出来的，尚未做过端到端运行。同一项检查也把守着 `config.json` 中的 `local_bearer_token`：它只对来自本机的直接请求在 `/mcp` 上有效。换成其他隧道时，这些请求头来自本项目以外的软件，结果未经测试：Tailscale 的文档没有说明已安装客户端的 Funnel 会加哪些转发头、传递什么样的 `Host`；Cloudflare 的情况见[让控制台只限本机访问](./cloudflare-tunnel.md#your-own-reverse-proxy)。完整流程见[远程认证](../concepts/remote-auth.md)。

:::caution[这个地址不是秘密]
Tailscale 会为这个地址签发公开的 TLS 证书。Tailscale 的文档说明，此后机器名和 tailnet 的 DNS 名称会公布在公开的证书透明度（Certificate Transparency）日志中（[Enabling HTTPS](https://tailscale.com/kb/1153/enabling-https)）。默认机器名是 `deskuse`。请假定别人能找到这个 URL。不要在 `tunnel.tsnet_hostname` 中填写隐私信息。
:::

## 用随包附带的边车程序设置

边车程序 `deskuse-tsfunnel.exe` 在程序内部运行自己的 Tailscale 节点。它不需要 Tailscale 客户端或 VPN 驱动，但需要一个 Tailscale 账号。套餐见 [Tailscale 的价格页面](https://tailscale.com/pricing)；Tailscale 的 [Funnel 文档](https://tailscale.com/kb/1223/funnel)（2026-12-03 查阅）说明 Funnel 在所有套餐中都可用。

1. **把两个程序放在同一个文件夹里**，例如 `C:\Tools\deskuse\deskuse.exe` 和 `C:\Tools\deskuse\deskuse-tsfunnel.exe`。
2. **用边车隧道启动服务器：**

   ```powershell
   C:\Tools\deskuse\deskuse.exe serve --tunnel tsnet --open-ui
   ```

   `--tunnel tsnet` 始终使用边车程序。双击 `deskuse.exe` 则使用 `auto` 模式，它可能会选中已安装的 Tailscale 客户端（见 [`auto` 如何选择隧道](#how-auto-chooses-a-tunnel)）。`--open-ui` 会在浏览器中打开本地控制台。
3. **登录 Tailscale。** 首次启动时，服务器会在浏览器中打开一个 `login.tailscale.com` 登录链接。同一个链接也会显示在控制台里，并以 `Action Link` 的形式打印在终端中。如果不想让它替你打开浏览器，请加上 `--no-auto-open-login`。
4. **开启 Funnel。** 登录后，服务器会显示第二个链接。它会打开一个 Tailscale 页面，请你为自己的 tailnet 批准 Funnel。Tailscale 要求开启 MagicDNS 和 HTTPS 证书，并在 tailnet 策略文件中加入 `funnel` 属性；修改策略文件需要你是该 tailnet 的 Owner、Admin 或 Network admin。服务器每隔几秒重新检查一次，直到 Funnel 可用。
5. **等待证书。** 边车程序会先申请 HTTPS 证书，然后才报告地址已就绪。Tailscale 提到，tailnet 域名的公网 DNS 记录最多可能需要 10 分钟才会出现。
6. **复制 MCP URL。** 隧道就绪后，控制台的**连接**视图会在 **MCP 地址**下显示这个 URL，旁边有**复制**按钮；托盘菜单项**复制 MCP 地址**也能复制它，终端也会打印出来。它的形式是 `https://<name>.<tailnet>.ts.net/mcp`；除非你改过 `tunnel.tsnet_hostname`，否则 `<name>` 就是 `deskuse`。
7. **从外部检查。** 在另一台设备上（例如使用移动数据的手机）打开 `https://<name>.<tailnet>.ts.net/health`。你应该会看到包含 `"ok": true` 的 JSON。

登录信息保存在数据目录（默认是 `%LOCALAPPDATA%\DeskUse`）下的 `tsnet_state` 文件夹中。之后再启动时会跳过第 3 到第 5 步，地址保持不变。如果边车程序意外退出，服务器会稍等片刻后重新启动它。

Tailscale 的文档说明，Funnel 中继服务器不会解密流量；TLS 在你的电脑上终止，也就是在边车程序里，边车程序再把请求交给 `127.0.0.1` 上的服务器。

## 已经装了 Tailscale 客户端时

在 `auto` 模式下，如果已安装 `tailscale.exe` 并且它正在运行，服务器就**不会**使用边车程序，而是对你已安装的 Tailscale 客户端执行：

```powershell
tailscale funnel --bg http://127.0.0.1:18765
```

这会把这台电脑自己的 Tailscale 名称（`https://<machine>.<tailnet>.ts.net`）发布在 443 端口上，并替换你在该端口上已有的任何 Funnel。正常关闭时，服务器会执行 `tailscale funnel --https=443 off`，但前提是 Funnel 是它开启的。

- 仍要使用边车程序：`serve --tunnel tsnet`。
- 有意使用已安装的客户端：`serve --tunnel tailscale`。
- 不使用隧道：`serve --tunnel none`。

## `auto` 如何选择隧道

`auto` 是默认模式。按以下顺序判断，第一条符合的规则生效：

1. `config.json` 中设置了 `tunnel.named_tunnel_token`：使用 Cloudflare 命名隧道（[教程](./cloudflare-tunnel.md)）。
2. 已安装 `tailscale.exe` 且其状态为 Running：使用已安装客户端的 Funnel。
3. 找到了 `deskuse-tsfunnel.exe`（配置的路径、程序旁边、数据目录的 `bin\` 中，或 `PATH` 上）：使用边车程序。
4. 已安装 `tailscale.exe` 但未运行：使用已安装的客户端（它会要求你登录）。
5. 以上都不满足：如果安装了 `cloudflared.exe`，使用 Cloudflare 快速隧道。这个地址每次启动都会变。

要让选择固定下来，把它写进 `config.json`：

```powershell
C:\Tools\deskuse\deskuse.exe config --tunnel-mode tsnet
```

## 配对客户端

远程客户端第一次连接时，会在你的浏览器中打开服务器的授权页面。你在那里输入电脑上显示的配对码。

- 配对码为 6 位数字，有效期 10 分钟，只能使用一次。配对成功后会生成新的配对码。
- 它显示在本地控制台中，可以从托盘菜单复制，并会在启动横幅中以 `Pairing Code` 的形式打印一次。横幅里的值 10 分钟后过期；控制台始终显示当前的配对码。
- 只在你自己刚刚从 AI 客户端打开的授权页面里输入配对码。授权页面会显示客户端的名称，以及授权后将返回的主机。任何人都可以注册一个客户端，再把指向你自己授权页面的链接发给你；在那里输入配对码，就等于把访问权限交给了对方。

速率限制可以防止配对码被猜中：

| 限制 | 值 |
|---|---|
| 尝试次数，所有客户端合计 | 每分钟 5 次 |
| 失败次数，所有客户端合计 | 每小时 15 次 |
| 输错 5 次后 | 配对码会被更换，所有人都要等待 60 秒；之后几轮重复出错时，依次等待 180 秒、600 秒 |
| 按客户端地址和客户端 ID 分别计 | 每次失败后等待 1、2、4……秒，最长 60 秒 |

由于这些限制是所有人共享的，知道你 URL 的人可以让你在一段时间内无法配对。本地控制台里的**换新码**按钮会更换配对码，并清除所有锁定。

## 关闭远程访问

- **只关这一次：** 用 `serve --tunnel none` 启动。
- **永久关闭：**

  ```powershell
  C:\Tools\deskuse\deskuse.exe config --tunnel-mode none
  ```

  如果开启了[开机自启动](./autostart-and-tray.md)，这一点很重要：开机自启动所用的启动器每次登录时都会使用 `config.json` 中的隧道模式。
- **停止服务器：** 从托盘菜单停止，或在它的终端里按 <kbd>Ctrl</kbd>+<kbd>C</kbd>。边车程序会随之停止，这个地址也不再响应。
- **如果用的是已安装的 Tailscale 客户端：** 程序崩溃或被强制结束后，Funnel 可能仍然开着。用 `tailscale funnel status` 检查，用 `tailscale funnel --https=443 off` 关闭。`tailscale funnel reset` 会清除该客户端的所有 Funnel 设置，包括你自己做的设置。
- **撤销已配对的客户端：** 没有客户端列表，也没有撤销按钮。请停止服务器，删除数据目录中的 `oauth\store.json`；所有客户端都必须重新配对。详见[远程认证](../concepts/remote-auth.md#revoke-access)。
- **切换 Tailscale 账号：** 控制台**设置**视图中**公网地址**一项的**切换 Tailscale 账号…** 按钮会先请你确认，然后删除边车程序的 `tsnet_state` 文件夹并开始新的登录，不管设置的是哪种隧道模式。在服务器停止时删除该文件夹，效果相同。
- **把这台电脑从 tailnet 中移除：** 见[卸载](../help/uninstall.md)。

## 限制

- Tailscale Funnel 是一项测试版（beta）功能。Tailscale 会施加不可配置的带宽限制，而且 Funnel 只监听 443、8443 和 10000 端口（[Funnel 文档](https://tailscale.com/kb/1223/funnel)，2026-12-03 查阅）。
- OAuth 作用域（scope）会对外声明，但不会强制执行：任何有效的令牌都能使用所有操作。
- 令牌未加密地存放在 `oauth\store.json` 中，所有密钥都以明文形式保存在 `config.json` 中。
- 如果你为无人值守登录设置了 `tunnel.tsnet_auth_key`，它会通过命令行传给边车程序，电脑上的其他程序可以读到它。
- `/health` 是公开的，OAuth 端点会发送 `Access-Control-Allow-Origin: *`。
- 目前还没有记录过与云端客户端的端到端测试。

DeskUse 是独立项目，与 Tailscale 和 Google 均无关联。

更多：[安全模型](../concepts/security-model.md) · [威胁模型](../concepts/threat-model.md) · [使用 Gemini 应用](../clients/gemini-app.md) · [操作指南](./index.md)
