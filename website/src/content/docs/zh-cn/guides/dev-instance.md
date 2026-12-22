---
title: "为开发运行第二个实例"
description: "在日常使用的 DeskUse 旁边运行一个开发副本：独立配置、另一个端口、不开隧道，以及需要避免的副作用。"
sidebar:
  label: 第二个实例
  order: 110
---

要在日常使用的 DeskUse 旁边运行开发构建，请用它自己的 `--config` 文件、另一个 `--port`、`--tunnel none` 和 `--no-tray` 启动；这样它的配置、令牌和单实例锁都是独立的，但桌面、剪贴板、文件、紧急停止和开机自启动项仍然是共用的。

本页面向贡献者。这套做法是根据代码和 `CONTRIBUTING.md` 推出来的；还没有人记录过两个 HTTP 实例并排运行的情况，所以请把它当作未测试，第一次运行时留意会发生什么。

## 哪些是独立的，哪些是共用的

| 使用 `--config` 后独立 | 无论怎样都共用 |
| --- | --- |
| `config.json` 及其中的密钥 | 真实的桌面：鼠标、键盘、窗口、焦点 |
| `policy.yaml` | 剪贴板 |
| OAuth 客户端和令牌（`oauth` 文件夹） | 你的文件和 Shell 的权限（你的 Windows 用户） |
| 隧道状态（`tsnet_state`） | 紧急停止：快捷键，以及任一实例的托盘和控制台中的停止 |
| 单实例锁 | 开机自启动项 `HKCU\...\Run\DeskUseRS` |
| 控制台密钥和配对码（在内存中） | 按窗口标题保护控制台窗口：每个实例都拒绝操作任何 DeskUse 控制台或授权页面，无论是自己的还是另一个实例的 |

`--config` 会把数据目录移到配置文件所在的文件夹，除非该文件自己设置了 `data_dir` 或 `policy_path`。它还会给实例一把自己的锁，这把锁根据配置文件的路径生成。只设置 `DESKUSE_DATA_DIR` 会移动数据，但**不会**移动锁：新进程会发现你正在运行的安装副本，打开它的控制台，然后退出。

## 启动开发实例

审批提示默认关闭（`autonomous_mode`）；下面的做法加上了 `--strict-approvals`，让开发实例中的高风险操作等你确认。

1. 构建代码（见[从源码构建](./build-from-source.md)）。`cargo build` 就够了；开发实例不需要 `scripts\build-release.ps1`。
2. 在 PowerShell 中，从仓库根目录运行：

   ```powershell
   $dev = Join-Path $env:TEMP "deskuse-dev"
   New-Item -ItemType Directory -Force $dev | Out-Null
   $env:DESKUSE_PRINT_CONSOLE_KEY = "1"
   cargo run -p winuse-cli -- --config "$dev\config.json" serve `
       --port 18799 --tunnel none --no-tray --no-auto-open-login --strict-approvals
   ```

   这个文件夹要放在仓库之外（仓库里还有发布脚本的输出文件夹 `release-artifacts\`），也要在 `%LOCALAPPDATA%\DeskUse` 之外。
3. 启动横幅（输出到 stderr）会在以 `Console Key` 开头的一行中打印控制台密钥。打开 `http://127.0.0.1:18799/ui`，在锁定界面输入这个密钥。
4. 在它的终端中按 <kbd>Ctrl</kbd>+<kbd>C</kbd> 停止这个实例。

各选项在这里的作用：

| 选项 | 原因 |
| --- | --- |
| `--config "$dev\config.json"` | 独立的配置、数据目录和锁。首次启动时会创建该文件，并生成新的密钥。 |
| `--port 18799` | 默认端口 18765 归你的安装副本使用。端口已被占用时，启动会报错并停止。 |
| `--tunnel none` | 不启动隧道进程，也不调用 Tailscale 或 Cloudflare。 |
| `--no-tray` | 不会出现第二个和第一个一模一样的托盘图标。 |
| `--no-auto-open-login` | 永远不会自行打开 Tailscale 登录页面。 |
| `--strict-approvals` | 高风险操作会在 Windows 对话框或开发控制台里等你回答，而不是直接执行。 |
| `DESKUSE_PRINT_CONSOLE_KEY=1` | 打印控制台密钥，因为没有托盘就没有已登录的链接。 |

明确写出 `serve`，启动时就不会打开浏览器。不要用 `.bat` 或 `.vbs` 启动器启动开发构建，也不要不带命令直接启动；那样会在浏览器中打开控制台，并使用默认配置。

你的 AI 客户端不会共用：与安装副本配对的 OAuth 客户端没有开发实例的令牌。请重新配对，或者通过 stdio 连接本地客户端。

### 不在浏览器中使用控制台

如果要用脚本检查控制台 API，请发送请求头 `X-WinUse-Console-Token: <key>` 和 `X-WinUse-Local: 1`。请求必须来自本机，`Host` 必须恰好是 `127.0.0.1:18799`（或 `localhost:18799`），不能带代理头，也不能来自其他源；否则都会得到 `403`。在无头浏览器中，你也可以打开 `/ui`，把密钥存进页面 `sessionStorage` 中的 `winuse_console_token`，然后重新加载。路由列表见 [HTTP 参考](../reference/http-api.md)。

### stdio 模式的开发实例

要用本地 AI 客户端测试，请登记开发版的二进制文件，并让它使用自己的配置：

```json
{ "command": "C:\\path\\to\\repo\\target\\debug\\deskuse.exe", "args": ["--config", "C:\\path\\to\\deskuse-dev\\config.json", "serve", "--stdio"] }
```

stdio 模式不获取锁，不启动 HTTP 服务器、隧道或托盘，也没有控制台。使用 `--strict-approvals` 时，它会在 Windows 对话框中询问。

## 需要避免的副作用

:::danger[这些不会因 --config 而分开]
1. **开机自启动。** 每个 Windows 用户只有一个 `DeskUseRS` 值。在开发实例中使用控制台的**登录 Windows 时启动**开关、托盘的复选框或 `autostart --enable` / `--disable`，都会覆盖或删除你安装副本的那一项。如果在开发实例里开启了它，你下次登录时这一项启动的会是带着自己 `--config` 文件的开发副本，而不是你的安装副本。不要在开发实例里动开机自启动。
2. **隧道。** 永远不要省略 `--tunnel none`。在 `auto` 模式下，开发实例可能会把已安装 Tailscale 客户端的 Funnel 切换到自己身上（并在退出时关闭它），或者注册第二个 Tailscale 节点。
3. **“切换 Tailscale 账号…”。** 控制台里的这个按钮不管隧道模式：它会删除开发实例的 `tsnet_state` 文件夹，只要能找到边车程序就会启动它，从而开始新的 Tailscale 登录。不要在开发控制台里按它。
4. **紧急停止和“只看不动”。** <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>、<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>、任一控制台中的**停止**，以及托盘中的**紧急停止**，会同时停下两个实例，也会停下应用通过 stdio 启动的每个 DeskUse。**只看不动**也一样：在其中一个实例里开启，对两个都有效。继续时则不同：**恢复**和关闭“只看不动”只对从同一个 `deskuse.exe` 文件运行的服务器有效。你的构建是另一个文件，所以这两件事要在每个实例里各做一次。2.1.1 及更早版本的安装副本不参与这一机制；请用它自己的托盘、控制台或快捷键停止它。
5. **真实的桌面。** 发给开发实例的 GUI 操作会移动你的鼠标、在你的窗口中输入、使用你的剪贴板。两个实例轮流使用桌面：一个操作最多等待 45 秒，等另一个实例用完桌面；超过时间则以 `TIMEOUT` 失败。2.1.1 及更早版本的安装副本不会轮流。Shell 和文件操作作用于你的真实文件。
6. **这台电脑上的 AI 客户端。** `connect`，以及控制台**连接**视图中的**添加**和**移除**，改动的是你平时使用的 AI 客户端的配置。如果从开发构建中执行，客户端以后启动的就是这个构建，而不是你的安装副本。请手动添加上面的条目；如果客户端支持，就把它放在单独的项目里。
7. **按名称结束进程。** `Stop-Process -Name deskuse` 会结束所有副本，包括你的安装副本。请用 <kbd>Ctrl</kbd>+<kbd>C</kbd>，或者只结束那一个进程 ID。
:::

### 是否使用 `--no-guards`

防护机制指的是紧急停止快捷键、在你碰鼠标或键盘时让 AI 暂停的底层鼠标和键盘钩子，以及实时浮层。

- **不加 `--no-guards`**（上面的做法）：钩子、浮层和紧急停止在开发实例中都有效。其中一个实例持有快捷键，并转达停止。修改人工让位或浮层相关的代码时，用这种方式。两个实例同时工作时，它们的状态条会上下排开。
- **加上 `--no-guards`**：开发实例完全没有快捷键、人工让位和浮层，也收不到你的安装副本发出的停止或“只看不动”。你的安装副本保留自己的快捷键。只有同时使用 `--strict-approvals`，并且你不需要这些功能时，才这样做。

## 相关页面

- [操作指南](./index.md)
- [从源码构建](./build-from-source.md)
- [开机自启动、托盘图标和本地控制台](./autostart-and-tray.md)
- [保持掌控：实时浮层、暂停、人工接管与紧急停止](../concepts/human-control.md)
- [安全模型](../concepts/security-model.md)
