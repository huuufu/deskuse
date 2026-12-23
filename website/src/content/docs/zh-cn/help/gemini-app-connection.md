---
title: "Gemini 应用连接 MCP 失败：检查与解决"
description: "Gemini 连接 MCP 失败怎么办：Gemini 应用无法添加或使用 DeskUse 时，检查资格、HTTPS 地址、配对码、锁定和重新授权。"
sidebar:
  label: "Gemini 应用无法连接"
  order: 30
---

Gemini 应用无法添加或使用 DeskUse 时，先检查四件事：你的账号是否有资格使用自定义应用，HTTPS 地址能否访问，配对码是否是当前有效的那个，以及授权是否已经过期。

Gemini 应用的整套流程还没有做过端到端测试（见[使用 Gemini 应用](../clients/gemini-app.md)），所以下面有些问题是根据代码推测会出现的，而不是实际观察到的。请按顺序逐节排查。

## Gemini 里没有“Custom apps”

很可能是你的账号不符合 Google 的条件。Google 目前只向以下用户开放自定义应用：年满 18 岁、身在美国、登录的是个人 Google 账号、开启了 History、使用英语版 Gemini；而且添加应用只能在电脑上的 Gemini 网页版中进行。带出处的完整说明见[使用 Gemini 应用](../clients/gemini-app.md#who-can-use-this-today)。

- 在电脑上打开 `gemini.google.com`，点击 **Settings**，再点击 **Connected Apps**。如果没有 **Connected Apps**，先点击 **Personal Intelligence**。
- 不支持工作和学校账号。请切换到个人账号。
- 如果你没有资格，请改用本机客户端：[连接 AI 客户端](../clients/index.md)。

## Gemini 不接受这个地址

1. **使用完整的 MCP 地址**：以 `https://` 开头、以 `/mcp` 结尾，例如 `https://<name>.<tailnet>.ts.net/mcp`。`http://127.0.0.1:18765/mcp` 这样的地址不可能成功，因为 Gemini 是从 Google 的服务器发起连接的。
2. **等隧道准备好。** 控制台里的 MCP 地址必须是公网的 `https://…/mcp` 地址，而不是本地的 `http://127.0.0.1:18765/mcp`。只要控制台的**连接**视图还显示“设置：第 1 步，共 3 步”（登录 Tailscale）或“设置：第 2 步，共 3 步”（启用 Funnel），隧道就还没有准备好。见[远程访问](../guides/remote-access.md)。
3. **从电脑外部检查这个地址**，例如用开着移动数据的手机访问：`https://<name>.<tailnet>.ts.net/health` 必须返回包含 `"ok": true` 的 JSON。
4. **检查 OAuth 的响应**，在任意 PowerShell 窗口中运行：

   ```powershell
   curl.exe -i -X POST https://<name>.<tailnet>.ts.net/mcp
   curl.exe https://<name>.<tailnet>.ts.net/.well-known/oauth-authorization-server
   ```

   第一条必须返回 `401`，并带有 `WWW-Authenticate: Bearer resource_metadata="…"` 响应头。第二条必须返回包含 `registration_endpoint` 的 JSON。如果这些响应里的主机名不是你的公网主机名，说明服务器前面的代理没有把它传过来（见 [Cloudflare Tunnel](../guides/cloudflare-tunnel.md#your-own-reverse-proxy)）。

Google 没有说明自定义应用接受哪些主机名或传输方式。如果四项检查都通过了，Gemini 仍然拒绝这个地址，请[报告给我们](#what-to-include-in-a-report)。

## Gemini 要求填写客户端 ID 或密钥

**Advanced features** 留空即可。服务器支持动态客户端注册（Dynamic Client Registration），Gemini 在不填写凭据时用的就是这种方式。`config.json` 中的 `auth.static_client_id` 使用固定的重定向地址，且没有和 Gemini 应用一起测试过。

## 授权页面提示请求无效

浏览器会显示“这个连接请求没有被接受”，并在“服务器返回的信息”下给出服务器的一行英文详细信息。常见的有：

### `unknown or unregistered client_id`

Gemini 之前完成的注册已经不存在了。在客户端完成配对之前，注册信息只保存在内存中，所以如果服务器在“Add”和“Approve”之间重启过，注册就会丢失。请在 Gemini 中删除这个自定义应用，再重新添加。

### `redirect_uri does not exactly match any registered URI for this client`

客户端要求跳转回一个它没有注册过的地址。请从 Gemini 那边重新开始。如果反复出现，请报告给我们。

### `code_challenge_method must be 'S256'`

服务器要求使用 S256 方式的 PKCE。不发送它的客户端无法连接。

## 授权页面提示配对码错误或已过期

授权页面显示“配对码不正确或已过期。请在这台电脑的控制台里查看当前的配对码。”

- 配对码 10 分钟内有效，且只能用一次。启动横幅里打印的配对码可能已经过期；请使用本地控制台里显示的配对码，或在托盘菜单中选择**复制配对码**。
- 配对成功后配对码会更换。每个新客户端都需要用新的配对码。
- 连续输错 5 次后，服务器会自动更换配对码，页面会显示“配对码连续输错，已被替换成新的。请在这台电脑的控制台里查看新配对码，并在 … 秒后重试。”请复制新的配对码。

## 授权页面提示尝试次数过多或需要等待

授权页面显示“尝试次数过多。请在 … 秒后重试。”这些频率限制由所有访问你授权页面的人共享：合计每分钟 5 次尝试、每小时 15 次失败；每输错一轮 5 次，就要依次等待 60 秒、180 秒、600 秒。知道你地址的其他人也可能触发这些限制。

在本地控制台中点击配对码旁边的**换新码**，就能解除所有锁定。然后用新的配对码再试一次。

## 配对成功，但 Gemini 随后报错

如果控制台的**活动**视图中有一条“客户端登录”（操作名 `oauth_authorize`），说明服务器已经接受了配对码，并带着授权码把 Gemini 重定向了回去。下一步是 Gemini 用这个授权码换取令牌，这发生在 Google 和你的服务器之间，不会被记录。

- 授权码 5 分钟内有效，且只能使用一次。如果没能及时完成兑换，请在 Gemini 中删除这个应用，再重新添加。
- [Google AI Developers Forum 上的一份社区报告](https://discuss.ai.google.dev/t/gemini-spark-custom-mcp-oauth-stops-after-302-callback-and-never-calls-token/177327)发现，另一个服务器的授权页面里有一条 `form-action` 规则拦住了 Google 的重定向，导致 Gemini 始终没有去请求令牌。本服务器的授权页面没有设置 `form-action` 规则。

## 一开始能用，后来不行了

- **地址变了。** Cloudflare 快速隧道每次启动都会换一个新地址。请在 Gemini 中删除这个自定义应用，用新地址重新添加，或者改用[固定的地址](../guides/remote-access.md)。
- **服务器或隧道没有在运行**，或者电脑处于睡眠或锁定状态。
- **令牌被删除了。** 在服务器停止期间删除了 `oauth\store.json`，或者换用了另一个 `--config` 或数据目录，都会清除所有配对。请重新添加应用并配对。
- **刷新令牌未被接受（待解决问题 R1）。** 访问令牌的有效期为 12 小时。刷新时，服务器会签发新的刷新令牌。如果客户端再次提交上一个令牌，在新令牌对被刷新或撤销之前，服务器会返回已签发的新令牌对。Google 的合作伙伴 OAuth 指南要求服务器不要轮换刷新令牌。2026 年 12 月，Gemini 应用在一次轮换约 16 分钟后的刷新被以 `invalid_grant` 拒绝，最可能是超出原来的 60 秒窗口后提交了上一个令牌。服务器改动之后的 6 天里，9 次刷新全部被接受，应用一直保持连接。如果你仍然遇到这种情况，请在 Gemini 中断开并重新连接这个应用，重新配对，并告诉我们发生的时间点。
- **30 天没有使用。** 每次刷新，客户端都会拿到一个新的、有效期 30 天的刷新令牌。如果客户端 30 天都没有刷新过（例如一直没有使用这个应用），就必须重新连接并配对。

## Gemini 一直要求确认

这个提示来自 Gemini，而不是服务器。Google 表示，Gemini 目前会要求你确认写入类操作，而服务器把它的 `deskuse` 工具标记为可能改动内容的工具。服务器无法关闭 Gemini 的这个提示。

如果你在电脑上看到一个标题为“DeskUse · 需要审批”的对话框，那是服务器自己的审批提示，只有在使用 `--strict-approvals` 时才会出现。见[开启审批提示](../guides/strict-approvals.md)。

## Gemini 没有描述任何图片，或者说看不到屏幕

这可能就是待解决问题 R2：一份第三方 README 称 Gemini 应用会丢弃 MCP 结果中的图片块。我们还没有核实。观测结果仍然会返回屏幕上元素的文本列表；可以让 Gemini 列出它收到的元素，或者让它带 OCR 进行观测。请告诉我们你看到的情况。

如果工具返回的是错误，请看错误码：`EMERGENCY_STOPPED` 或 `HUMAN_TAKEOVER` 表示 AI 处于停止状态，直到你按下屏幕顶部状态条里或控制台中的**恢复**，或者托盘菜单中的**恢复 AI 控制**；`USER_CONTROL` 表示你正在使用电脑；截屏错误中提到屏幕锁定，则表示桌面已锁定。见[故障排查](./troubleshooting.md)。

## 报告中应包含什么

请使用[客户端兼容性表单](https://github.com/huuufu/deskuse/issues/new?template=client_compatibility.yml)，并写明：

- DeskUse 的版本（`deskuse.exe --version`）和隧道模式；
- 日期和时间，以及哪一步失败了（添加、授权页面、第一次对话、之后）；
- Gemini 或授权页面上显示的确切信息；
- `deskuse.exe doctor` 的输出，删掉 `tailscale_permanent_mcp_url` 和所有主机名。

绝不要附上你的 MCP 地址或 tailnet 名称、配对码、令牌（`wuat_…`、`wurt_…`）、`config.json`、`oauth\store.json`，以及 `tsnet_state` 文件夹里的任何东西。公开 issue 里的配对码或令牌，等于把你电脑的访问权限交了出去。

相关页面：[远程认证](../concepts/remote-auth.md) · [故障排查](./troubleshooting.md) · [帮助](./index.md)
