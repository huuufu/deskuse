---
title: "让 AI 使用 Chrome：在调试端口上运行单独登录的配置文件"
description: "用远程调试端口启动单独配置文件的 Chrome，让 AI 列出标签页、打开网址并读取页面文本；以及这会暴露什么、如何安全使用。"
sidebar:
  label: Chrome（调试端口）
  order: 50
---

DeskUse 可以通过 Chrome DevTools 协议（CDP）列出 Chrome 窗口的标签页、打开标签页或在标签页中跳转，以及读取页面文本，但前提是你自己用远程调试端口启动 Chrome；服务器永远不会替你这么做。

由于 Chrome 136 及更高版本会对你平时用的 Chrome 配置文件忽略调试端口，实际上这意味着要使用一个单独的 Chrome 配置文件：用它自己的用户数据文件夹启动，并在其中登录一次。本页介绍具体做法，并解释为什么开着调试端口是一种风险。

:::caution[尚未在当前版本的 Chrome 上测试]
本页对浏览器操作的描述来自服务器代码。目前还没有人记录过用 Chrome 136 或更高版本加单独配置文件测试这些操作的结果。请通过 issue 跟踪器报告你的结果（见[获取帮助](../help/support.md)）。
:::

## 浏览器操作能做什么

统一工具 `deskuse` 中有四个浏览器操作（使用 `--full-tools` 时是四个单独的工具）。其中三个使用 CDP，一个不用。

| 操作 | 是否使用 Chrome | 作用 | 风险级别 |
| --- | --- | --- | --- |
| `browser_list_tabs` | 是 | 列出打开的页面标签页：id、标题、URL 和类型。使用 `filter` 时，只列出标题或 URL 中包含该文本（不区分大小写）的标签页。标题敏感的标签页会显示为 `[REDACTED_SENSITIVE_WINDOW]`，并附带它的 URL。结果不包含各标签页的 DevTools WebSocket 地址。 | 只读 |
| `browser_navigate` | 是 | 在标签页中加载一个 `http://` 或 `https://` URL，或在新标签页中打开（`new_tab: true`）。 | 打开网页地址时为低风险（L1）；打开环回地址或解析到环回地址的主机名时为高风险（L3，[见下文](#what-the-server-refuses)）。计入操作速率限制。 |
| `browser_dom_snapshot` | 是 | 不截图直接读取标签页：标题、URL、页面的可见文本（最多 `max_chars` 个字符，默认 12,000），以及最多 80 个链接、按钮和表单字段及其文字。密码框显示为 `[PASSWORD]`。标题敏感的标签页不会被读取。 | 只读 |
| `browser_scrape` | **否** | 服务器用普通 HTTP 请求抓取一个公开的 `http(s)` 页面（不经过浏览器，不带 Cookie，不执行 JavaScript），返回标题、文本和链接。响应最多读取 8 MiB。 | 只读 |

审批提示默认关闭，只有使用 `--strict-approvals` 时才会开启。即便开启，也只有用 `browser_navigate` 打开环回地址或解析到环回地址的主机名时会询问；其他浏览器操作从不被评为高风险。

需要注意的细节：

- **用的是哪个标签页。** AI 没有给出 `tab_id` 时，`browser_navigate` 和 `browser_dom_snapshot` 会使用 Chrome 自身目标列表中的第一个页面标签页，不一定是你正在看的那个。请让 AI 先调用 `browser_list_tabs`，再传入 `tab_id`。
- **快照是怎么读取的。** 服务器会在页面中运行一段固定的内置脚本来收集文本。AI 不能提供自己的 JavaScript，不能关闭标签页，也不能发送其他 CDP 命令。
- **不能通过 CDP 点击或输入。** 要点击按钮或填写表单，AI 会对 Chrome 窗口使用普通的屏幕操作（`observe`、`click`、`type`）。见[截图与屏幕识别](../concepts/observation.md)。
- **你已登录的页面都能被看到。** 快照按你的登录状态读取页面。非密码的表单字段值也会包含在内。
- **文本处理。** 快照和抓取得到的文本，以及标签页列表中的标题和 URL，都会按策略中的密钥格式脱敏，并作为不可信内容标记给模型。

参数见[工具参考](../reference/tools.md)。

## 开始之前

- 与服务器位于同一台电脑上的 Google Chrome。提供相同 DevTools 端点的其他基于 Chromium 的浏览器也许可用，但未测试。
- 服务器的 `system_tools.chrome_cdp_url` 设置，默认是 `http://127.0.0.1:9222`。如果你用别的端口，请在 `config.json` 中修改（见[配置参考](../reference/config.md)），然后重启服务器。
- 浏览器工具组必须开启（`system_tools.enable_browser`，默认开启）。

## 用调试端口启动 Chrome

从 Chrome 136 起，Chrome 不再对默认的配置文件夹接受 `--remote-debugging-port`。这个开关必须与指向另一个文件夹的 `--user-data-dir` 一起使用（[Chrome for Developers，“Changes to remote debugging switches to improve security”，2025-03-17](https://developer.chrome.com/blog/remote-debugging-port)）。那个文件夹保存的是一个单独的配置文件，有自己的登录状态、Cookie 和扩展程序。

1. 为单独的配置文件选一个文件夹，例如 `%LOCALAPPDATA%\chrome-ai-profile`。不要使用 Chrome 自己的 `User Data` 文件夹。
2. 带上这两个开关启动 Chrome。在 PowerShell 中：

   ```powershell
   & "C:\Program Files\Google\Chrome\Application\chrome.exe" `
       --remote-debugging-port=9222 `
       --user-data-dir="$env:LOCALAPPDATA\chrome-ai-profile"
   ```

   如果 Chrome 装在别处，请相应调整 `chrome.exe` 的路径。
3. 在打开的窗口中，只登录 AI 需要用到的网站。
4. 检查服务器能否连上 Chrome：

   ```powershell
   C:\Tools\deskuse\deskuse.exe doctor
   ```

   在 JSON 输出中，`chrome_cdp_reachable` 应为 `true`，`chrome_cdp_url` 应显示你使用的地址。
5. 让 AI 列出标签页，例如：“列出我的 Chrome 标签页。不要打开任何网址。”

每次想用浏览器操作时，都要重新这样启动 Chrome。从开始菜单或任务栏启动的 Chrome 没有调试端口，这时浏览器操作会失败，错误信息中包含 `launch Chrome with --remote-debugging-port=9222`。

## 开着的调试端口会暴露什么

:::danger[你电脑上的任何程序都能控制这个 Chrome]
Chrome 带调试端口运行时，你电脑上运行的任何程序都可以不用密码连接 `127.0.0.1:9222`。它能读取该配置文件的所有页面和 Cookie，在任意标签页中运行 JavaScript，并以你的身份操作该配置文件已登录的所有网站。Chrome 在上文链接的博客文章中，把通过这个端口窃取 Cookie 列为 Chrome 136 这项改动的原因。
:::

降低风险的方法：

- **这个单独的配置文件只用于 AI 工作。** 只登录任务需要的账号。不要在里面登录银行、密码管理器或你的主邮箱。
- **只在需要时启动带调试端口的 Chrome**，用完后关闭它的所有窗口，确保不会有带调试端口的 Chrome 进程继续运行。
- **让端口只留在本机。** 不要添加让它监听其他地址的开关，也不要转发这个端口。
- **别忘了 Shell。** 服务器自身的浏览器操作不能点击，也不能运行脚本，但它的 Shell 操作以你的 Windows 用户身份运行命令，而策略并不阻止这些命令连接调试端口。从 Shell 向 `127.0.0.1:9222` 发出一个普通的 Web 请求被评为中风险，所以即使开启了[严格审批模式](./strict-approvals.md)，也会不经提示直接执行。“不能通过 CDP 点击”只是浏览器操作的限制，不是安全边界。真正靠得住的保护，是这个调试用配置文件登录了哪些账号。
- **审批关闭时，不要让它在无人看守的情况下运行。** 见[安全模型](../concepts/security-model.md)和[威胁模型](../concepts/threat-model.md)。

## 服务器会拒绝什么

- 任何不是 `http://` 或 `https://` 的 URL（`javascript:`、`data:`、`file:`、`chrome:` 等）。
- 服务器自己的控制台、本地 API 和 OAuth 页面：环回地址上、位于服务器端口或 `/ui`、`/api/local/`、`/oauth/` 之下的 URL。显示这些页面的标签页（按 URL 或标签页标题判断）不会出现在 `browser_list_tabs` 的结果中，其他 CDP 操作也会拒绝它们。
- `browser_navigate` **不会**拒绝其他环回地址，所以 AI 可以打开 `http://localhost:3000` 这样的本地开发服务器，也可以打开 Chrome 自身调试端口的页面（`http://127.0.0.1:9222/…`）。策略把这类跳转评为高风险（L3），与启动同一个地址相同：默认无需确认直接执行；开启严格审批时每次都会询问你，并且没有“允许同类操作”选项。评级之前，服务器会查询主机名，最多等待 1.5 秒，所以解析到 `127.0.0.1` 这类环回地址的公网域名也会像环回地址一样评级（解析到这台电脑某个网络地址的名称不会这样评级，`example.com`、`example.net` 和 `example.org` 也不做查询）。之后 Chrome 会自己再解析一次这个名称，所以在这两次解析之间改变了解析结果的名称拦不住；没能及时解析出来的名称，则按它的文本评级。`browser_scrape` 会拒绝所有环回地址，包括重定向到环回地址的情况，以及在连接时解析到环回地址的任何主机名。
- 标题匹配敏感标题模式（密码管理器、恢复短语之类）的标签页：`browser_dom_snapshot` 拒绝读取它们，`browser_list_tabs` 列出它们时不显示标题。它们的 URL 仍会被列出。

## 故障排查

| 现象 | 原因和解决方法 |
| --- | --- |
| 错误信息包含 `Chrome CDP unreachable` 和 `launch Chrome with --remote-debugging-port=9222` | Chrome 没有带调试端口运行，或者端口与 `chrome_cdp_url` 不一致。按上文的方法启动，然后运行 `doctor`。 |
| Chrome 已启动，但 `doctor` 仍显示 `chrome_cdp_reachable: false` | Chrome 136 及更高版本在没有指向非默认文件夹的 `--user-data-dir` 时会忽略端口。请加上这个开关。如果 Chrome 已经在用这个配置文件夹运行，新开关可能不生效；关闭它的所有窗口后重新启动。 |
| `no open Chrome page tabs found` | 带调试端口的 Chrome 没有打开任何普通页面标签页。打开一个即可。 |
| `POLICY_DENIED`，并提示“Only protected ... tabs are open” | 打开的标签页只有服务器自己的控制台或授权页面。请打开另一个标签页。 |
| `POLICY_DENIED: tool group 'browser' is disabled in config.json` | `system_tools.enable_browser` 为 `false`。 |

更多解决方法见[故障排查](../help/troubleshooting.md)页面。

## 相关页面

- [操作指南](./index.md)
- [让 AI 自动处理 Excel、Word、PDF 和 CSV 文件](./office-documents.md)
- [开启审批提示](./strict-approvals.md)
- [安全模型](../concepts/security-model.md)
