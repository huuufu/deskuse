---
title: "MCP 远程认证：OAuth 2.1 与配对码"
description: "远程客户端如何获得 DeskUse 的访问权限：发现、客户端注册、PKCE、6 位配对码、令牌有效期，以及有哪些限制。"
sidebar:
  label: "远程认证"
  order: 80
---

远程 AI 客户端通过内置的 OAuth 2.1 授权服务器获得 DeskUse 的访问权限：它先发现服务器、注册自己，再把你带到授权页面，你在那里输入只显示在你电脑上的 6 位配对码；之后，它在 `/mcp` 端点上使用短期有效的访问令牌。

这适用于 HTTP 模式，也就是远程客户端使用的模式。stdio 模式下没有网络、OAuth 或配对码。以下流程已于 2026-12-07 在 Windows 11（Build 26200）上通过独立 OAuth 2.1 客户端完成端到端实测；Gemini 网页/手机应用、claude.ai 等第三方云端托管客户端尚未做过端到端测试。

## 流程详解

1. **质询。** 客户端在没有令牌的情况下调用 `/mcp`（`POST`、`GET`、`HEAD` 或 `DELETE`）。服务器返回 `401`，并带上：

   ```text
   WWW-Authenticate: Bearer resource_metadata="https://<name>.<tailnet>.ts.net/.well-known/oauth-protected-resource/mcp"
   ```

2. **受保护资源元数据（RFC 9728）。** 客户端读取这份文档。文档中给出资源（`…/mcp`）、授权服务器（同一个源）、`bearer_methods_supported: ["header"]` 以及作用域。
3. **授权服务器元数据（RFC 8414）。** 客户端读取 `/.well-known/oauth-authorization-server`。同一份文档也在 `/.well-known/openid-configuration`、这两个路径末尾加上 `/mcp` 的路径，以及 `/mcp/.well-known/` 下提供。它列出：

   | 字段 | 值 |
   |---|---|
   | `authorization_endpoint` | `<origin>/oauth/authorize` |
   | `token_endpoint` | `<origin>/oauth/token` |
   | `registration_endpoint` | `<origin>/oauth/register` |
   | `revocation_endpoint` | `<origin>/oauth/revoke` |
   | `response_types_supported` | `code` |
   | `grant_types_supported` | `authorization_code`、`refresh_token` |
   | `token_endpoint_auth_methods_supported` | `none`、`client_secret_post`、`client_secret_basic` |
   | `code_challenge_methods_supported` | `S256` |
   | `scopes_supported` | `mcp:desktop`、`mcp:system`、`mcp:tools` |

4. **动态客户端注册（RFC 7591）。** 客户端把自己的名称和重定向 URI 提交到 `/oauth/register`，得到一个客户端 ID（`dcr_` 加 24 个十六进制字符）。公共客户端（`none`）不会得到密钥；请求 `client_secret_post` 或 `client_secret_basic` 的客户端会得到一个。注册不需要认证。
5. **授权页面。** 客户端在你的浏览器中打开 `/oauth/authorize`，带上 `response_type=code`、它的客户端 ID、一个重定向 URI，以及方法为 `S256` 的 PKCE `code_challenge`。只有当客户端已注册、重定向 URI 与某个已注册的 URI 完全一致、并且质询有效时，才会显示这个页面；否则会显示一个无法提交的错误页面。页面以服务器的界面语言显示。页面上显示：客户端名称，并标注“由客户端自行填写，未经验证”；它将返回的地址（协议、主机和端口）；已连接的客户端能做什么；一条说明，指出除非这台电脑运行在严格审批模式下，否则审批提示是关闭的；以及一条警告，提醒你只有当这个连接是你自己刚刚发起的时候才继续。客户端 ID 和请求的作用域位于“技术细节”下。
6. **配对码。** 你输入电脑上显示的 6 位配对码并批准。服务器在同一步中校验并更换这个配对码，把客户端标记为已授权并保存，在操作日志中写入一条 `oauth_authorize` 记录，然后把你的浏览器重定向回客户端，附上一个一次性授权码（`ac_…`，5 分钟内有效）。选择拒绝时，重定向会带上 `error=access_denied`。
7. **令牌交换。** 客户端把授权码、同一个重定向 URI 和 PKCE verifier 提交到 `/oauth/token`。verifier 错误会使这个授权码作废。响应中包含访问令牌（`wuat_…`）、刷新令牌（`wurt_…`）、`token_type: Bearer` 和 `expires_in`。
8. **调用。** 客户端在每个 `/mcp` 请求中发送 `Authorization: Bearer <access token>`。
9. **刷新。** 访问令牌过期后，客户端把刷新令牌提交到 `/oauth/token`。服务器轮换该令牌对并签发新的访问令牌和新的刷新令牌，旧的访问令牌立即失效。如果客户端再次提交上一个刷新令牌（响应丢失、重试、并行刷新或使用了旧副本），只要新令牌对自己没有被刷新或撤销，服务器就返回已签发的同一对新令牌，而不是 `invalid_grant`。对每次刷新都用客户端密钥认证的客户端，只要旧刷新令牌本身仍在有效期内（默认 30 天）就一直有效；对公开客户端（没有客户端密钥）则持续 60 秒。如果届时新令牌对的访问令牌已过期，服务器会替客户端刷新这对新令牌，因此不会返回已失效的访问令牌。新令牌对被再次刷新后，或链条中任何令牌经 `/oauth/revoke` 撤销后，旧刷新令牌会得到 `invalid_grant`。

## 能保证什么

- 没有你电脑上显示的配对码，远程客户端就拿不到令牌。
- 必须使用 S256 方法的 PKCE；不带 PKCE 的请求永远到不了授权表单，不带 verifier 的令牌请求会失败。
- 重定向 URI 必须完全一致。注册的重定向 URI 必须是带主机的 `https://`，或者是 `127.0.0.1`、`localhost` 或 `::1` 上的普通 `http://`，并且不能带片段（fragment）。
- 授权码只能用一次；刷新令牌每次使用都会轮换；再次提交上一个刷新令牌时，在新令牌对被刷新或撤销之前，会得到同一对新令牌（公开客户端为 60 秒）。
- 猜测配对码受速率限制，输错 5 次后配对码会被更换。

## 配对码与速率限制

配对码为 6 位十进制数字，有效期 10 分钟。控制台或托盘读取配对码时，如果剩余时间不足 15 秒，就会生成一个新的，所以控制台显示的总是可用的配对码。它也会在启动横幅中打印一次。你可以随时在本地控制台中更换配对码，这也会清除所有锁定。把 `auth.require_pairing_code` 设为 `false` 会从授权页面上去掉配对码；这样一来，任何能打开这个页面的人都能批准客户端。

| 限制 | 值 |
|---|---|
| 配对尝试（所有客户端合计） | 每分钟 5 次 |
| 配对失败（所有客户端合计） | 每小时 15 次 |
| 输错 5 次之后 | 更换配对码；全局等待 60 秒，之后每再出现一轮，依次等待 180 秒、600 秒 |
| 每个客户端地址和每个客户端 ID | 每次失败后等待 1、2、4……秒，最长 60 秒；最多跟踪 512 个地址 |
| 客户端注册 | 每分钟 20 次；最多 8 个重定向 URI，每个最长 512 个字符；名称最长 128 个字符 |
| 已注册的客户端 | 最多 256 个；满了以后丢弃最早的未配对注册，绝不丢弃已配对的 |

客户端地址是 `X-Forwarded-For` 的最后一项，或者连接本身的地址。未配对的注册只保存在内存中，所以重启后就没有了。

## 令牌有效期与存储

| 项目 | 有效期 | 设置 |
|---|---|---|
| 配对码 | 10 分钟，只能用一次 | 固定 |
| 授权码 | 5 分钟，只能用一次 | 固定 |
| 访问令牌 | 12 小时 | `auth.access_token_ttl_sec`（43200） |
| 刷新令牌 | 自签发起 30 天；每次刷新时更换 | `auth.refresh_token_ttl_sec`（2592000） |

由于每次刷新都会签发一个新的 30 天刷新令牌，只要客户端至少每 30 天刷新一次，就会一直保持连接，直到你撤销它。

已配对的客户端和所有令牌都**以未加密形式**保存在数据目录（默认为 `%LOCALAPPDATA%\DeskUse`）的 `oauth\store.json` 中。任何能读取这个文件的人都能使用这些令牌。令牌是不透明的随机字符串，没有签名（`auth.oauth_signing_secret` 会生成，但不用于签名）。出现在工具输出中的令牌和客户端密钥会被替换为 `[REDACTED:RUNTIME_SECRET]`。

## 撤销访问权限

- **单个令牌：** 客户端可以把它提交到 `/oauth/revoke`（RFC 7009 风格）；未知令牌也会得到 `200`。撤销一对令牌中的任意一个，两个都会被撤销。在 Gemini 应用中移除自定义应用时，它是否会调用这个端点，尚未核实。
- **所有客户端：** 没有客户端列表，也没有撤销按钮。停止服务器，删除 `oauth\store.json`，然后重新启动。这个文件只在启动时读取。正在运行的服务器把令牌保存在内存中，并会在下一次变更时重新写入这个文件，所以在服务器运行时删除它不会撤销任何东西。之后每个客户端都必须重新配对。
- **更换配对码**不会撤销已有的令牌。它只影响新的配对。

## 静态客户端

`config.json` 中包含一个预先注册的客户端，即 `auth.static_client_id` 和 `auth.static_client_secret`（认证方式为 `client_secret_post`），供无法自行注册的客户端使用。它的重定向 URI 固定为 `https://gemini.google.com` 和 `http://127.0.0.1` 这两个地址，而重定向 URI 必须完全一致，所以它只适用于返回到这两个地址之一的客户端。它还没有和任何客户端一起测试过。请优先使用自动注册。

## 本地 Bearer 令牌

`auth.local_bearer_token`（`wu_…`，位于 `config.json` 中）是一个给本机工具用的固定令牌。只有当请求直接来自这台电脑时，`/mcp` 才会接受它：连接来自环回地址，请求中不含 `X-Forwarded-Host`、`X-Forwarded-For`、`X-Forwarded-Proto`、`CF-Connecting-IP` 或 `Forwarded` 中的任何一个请求头，并且 `Host` 是环回地址。会添加这些请求头的隧道或代理无法使用它。任何在你的 Windows 账户下运行的程序都能读取 `config.json`，并在本机使用这个令牌。

## 不能保证什么

- **作用域不强制执行。** 作用域会被公布、请求和保存，但任何有效的访问令牌都能调用每个工具的每个操作。没有按客户端区分的权限。
- **`resource` 参数**（RFC 8707）会被接受并保存，但使用令牌时不做检查。
- **注册是开放的。** 任何能访问这个 URL 的人都能注册客户端，并打开你的授权页面。授权页面显示的是客户端自己选的名称（如果客户端没有提供，则显示“Unnamed MCP client”），所以这个名称证明不了任何事。只在你自己刚刚打开的页面中输入配对码，并检查它将返回的主机。
- **配对码空间很小：** 只有一百万种可能。防护依赖速率限制。
- **CORS 是开放的。** 元数据、注册、令牌、撤销和 `/mcp` 端点都会发送 `Access-Control-Allow-Origin: *`。`config.json` 中的 `server.allowed_origins` 没有被使用。
- **`auth.require_auth: false` 会完全关闭** `/mcp` 上的认证。使用隧道时绝不要这样设置。
- **密钥以明文保存**在 `config.json` 和 `oauth\store.json` 中。

## 给客户端开发者的说明

- **发现。** 根路径下的 `/.well-known/oauth-authorization-server` 会返回 `200`，所以先尝试这个路径、而且不做回退的客户端（Google 对其 Connected Apps 平台就是这样描述的）也能找到它。issuer 是公网源，根据 `X-Forwarded-Host` 或 `Host` 推算得出；`*.ts.net` 和 `*.trycloudflare.com` 主机总是报告为 `https`。
- **不支持 Client ID Metadata Documents。** 服务器只提供动态客户端注册。偏好元数据文档的客户端必须回退到注册。这是据代码推导的结论，未用这类客户端测试。
- **刷新令牌轮换（待解决问题 R1）。** Google 面向 Connected Apps 合作伙伴的 [OAuth 2.1 实现指南](https://developers.google.com/connected-apps/mcp/oauth)（最后更新于 2026-09-14）指出，服务器应避免轮换刷新令牌，而返回同一个刷新令牌并延长其有效期。该指南面向合作伙伴，并非针对用户自行添加的自定义应用。DeskUse 每次刷新都会轮换。2026 年 12 月，每天刷新一周都正常之后，Gemini 应用在一次轮换约 16 分钟后的刷新请求被以 `invalid_grant` 拒绝；日志没有记下它提交的是哪个令牌，最可能是超出原来的 60 秒窗口后又提交了上一个刷新令牌。Gemini 随即断开连接，直到用户重新连接。这次改动之后，DeskUse 会用已签发的新令牌对应答这类迟到的重放。改动之后的 6 天里，9 次刷新全部被接受，Gemini 一直保持连接；更长时间的记录目前还没有。
- **授权页面的响应头。** 授权页面发送 `X-Frame-Options: DENY`、`Cache-Control: no-store`，以及一个不含 `form-action` 指令的 Content-Security-Policy，这样浏览器才能跟随重定向回到客户端。`Origin` 不匹配的跨源表单提交会被拒绝。
- **传输。** `/mcp` 接受带 JSON-RPC 的 `POST`，并用 JSON 响应；只有当客户端只接受事件流时，才改用只含一个事件的 `text/event-stream` 响应体。`GET /mcp` 返回 `405`：没有服务器发起的事件流。接受的协议版本：`2024-11-05`、`2025-03-26`、`2025-06-18`。

相关页面：[远程访问](../guides/remote-access.md) · [HTTP 端点](../reference/http-api.md) · [威胁模型](./threat-model.md) · [安全模型](./security-model.md) · [使用 Gemini 应用](../clients/gemini-app.md) · [核心概念](./index.md)
