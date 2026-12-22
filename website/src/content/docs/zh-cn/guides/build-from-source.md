---
title: "从源码构建 DeskUse"
description: "在 Windows 上从源码构建 Rust 工作区和 Go 隧道边车程序，安全地运行测试，并了解发布脚本做了什么。"
sidebar:
  order: 100
---

要在 Windows 上从源码构建 DeskUse，请安装带 MSVC 目标的当前稳定版 Rust 工具链，然后运行 `cargo build --release --locked -p winuse-cli`；只有需要 Tailscale 隧道时才构建 Go 隧道边车程序；运行测试之前，务必先把 `DESKUSE_DATA_DIR` 设为一个临时文件夹。

下面的步骤与仓库根目录下的 `CONTRIBUTING.md` 一致，该文件还介绍了提交信息和拉取请求（pull request）的规范。代码的结构见[工作原理](../concepts/how-it-works.md#the-crates)。

## 环境要求

| 工具 | 用途 | 说明 |
| --- | --- | --- |
| Windows 11 x64 | 运行和测试 | 所有 Win32 代码都只能在 Windows 上运行。其他 Windows 版本未测试。 |
| Rust 稳定版，带 `x86_64-pc-windows-msvc` 目标、`rustfmt` 和 `clippy` | 服务器 | 最低支持版本是 1.89（`Cargo.toml` 中的 `rust-version`）。CI 使用当前的稳定版工具链构建。 |
| Microsoft C++ Build Tools（“使用 C++ 的桌面开发”/“Desktop development with C++”工作负载，含 Windows SDK） | MSVC 链接器 | MSVC Rust 目标需要它。 |
| Go，版本以 `sidecars/tsfunnel/go.mod` 为准 | 仅用于隧道边车程序 `deskuse-tsfunnel.exe` | 在默认的 `GOTOOLCHAIN` 设置下，较旧的 Go 会自动下载所需的版本。 |

用 [rustup](https://rustup.rs/) 安装 Rust，然后运行：

```powershell
rustup toolchain install stable --component rustfmt --component clippy
```

构建或运行服务器都不需要 Python、Node.js 或 .NET。

## 构建服务器

在仓库根目录下执行：

1. 调试构建整个工作区：

   ```powershell
   cargo build --workspace
   ```

2. 发布构建二进制文件：

   ```powershell
   cargo build --release --locked -p winuse-cli
   ```

   产物是 `target\release\deskuse.exe`。release 配置使用 thin LTO 和单个 codegen unit，并剥离符号。`.cargo\config.toml` 会静态链接 C 运行时（`-C target-feature=+crt-static`），所以程序不需要 Visual C++ Redistributable（Visual C++ 可再发行组件包）；如果你的环境中设置了 `RUSTFLAGS` 或 `CARGO_ENCODED_RUSTFLAGS`，cargo 会忽略这个文件里的参数。

3. 检查构建结果，不会改动你电脑上的任何东西：

   ```powershell
   .\target\release\deskuse.exe --version
   .\target\release\deskuse.exe doctor
   ```

   `doctor` 只读取，不会创建配置。在阅读[为开发运行第二个实例](./dev-instance.md)之前，不要在已安装的副本旁边用源码构建的程序启动 `serve`。

## 构建隧道边车程序（可选）

`deskuse-tsfunnel.exe` 是一个单独的 Go 程序：一个内嵌的 Tailscale 节点，让本地服务器可以通过 Tailscale Funnel 访问。只有测试 `tsnet` 和 `auto` 隧道模式时才需要它。服务器按以下顺序查找它：`config.json` 中的 `tunnel.tsnet_path`、`deskuse.exe` 旁边、数据目录的 `bin\` 文件夹，以及 `PATH`。

```powershell
cd sidecars\tsfunnel
$env:CGO_ENABLED = "0"
go vet ./...
go build -trimpath -o ..\..\target\release\deskuse-tsfunnel.exe .
cd ..\..
```

把输出写到 `target\release\`，它就会和发布版二进制文件放在一起，服务器能在那里找到它。

发布脚本构建它时会加上额外的参数，去掉用不到的 Tailscale 功能并剥离符号：`-buildvcs=false -trimpath -tags ts_omit_aws,ts_omit_ssh,ts_omit_webclient,ts_omit_taildrop,ts_omit_drive,ts_omit_bird,ts_omit_capture,ts_omit_kube,ts_omit_systray,ts_omit_tap,ts_omit_wakeonlan,ts_omit_tpm -ldflags="-s -w"`。如果带这些标签的构建失败，它会去掉标签重试。

## 语言版本构建

用户界面语言（控制台、托盘、对话框）在运行时选定：依次看 `--lang <tag>`、环境变量 `DESKUSE_LANG`、`config.json` 中的 `"language"`（用 `deskuse config --language <tag>` 设置）、Windows 的显示语言，最后是英语。英语总是会编译进去。每种译文是一个 Cargo 特性 `locale-<tag>`（目前有 `locale-ja` 和 `locale-zh-cn`），两者都是默认特性，所以直接运行 `cargo build` 得到的就是发布版附带的通用构建。单语言版本的二进制文件不包含其他语言的文案目录：

```powershell
cargo build --release --locked -p winuse-cli --no-default-features --features locale-ja
cargo build --release --locked -p winuse-cli --no-default-features   # English only
```

每个构建都内嵌同一份默认策略 `config/default_policy.yaml`，其中的风险关键词覆盖英语、日语和中文。发给模型的工具描述和错误信息，在所有构建中都是英文。如何添加一种界面语言，见 `locales/README.md`。

## 运行测试

:::danger[先设置 DESKUSE_DATA_DIR]
部分测试使用默认配置。如果没有设置 `DESKUSE_DATA_DIR`，它们会写入 `%LOCALAPPDATA%\DeskUse`，也就是你真实安装所用的数据目录。
:::

1. 为当前 PowerShell 会话把数据目录指向一个临时文件夹：

   ```powershell
   $env:DESKUSE_DATA_DIR = Join-Path $env:TEMP "deskuse-test-data"
   ```

2. 运行测试：

   ```powershell
   cargo test --workspace --locked
   ```

需要真实桌面的测试默认会被忽略。它们会移动鼠标、显示窗口并输入文字，所以只应在没有人使用的桌面上运行。第二条命令包含的测试中，名称以 `quietly` 开头的既不会移动鼠标，也不会把窗口切到前台；在 `--` 之前加上 `quietly`，就只运行这些测试：

```powershell
cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
cargo test -p winuse-mcp --test desktop -- --ignored --test-threads=1 --nocapture
```

要像 CI 那样测试单语言版本，请保留 `--workspace`，并通过 `winuse-common` 指定特性；用 `-p <crate>` 运行时只会构建英语版本：

```powershell
cargo test --workspace --locked --no-default-features
cargo test --workspace --locked --no-default-features --features winuse-common/locale-ja
cargo test --workspace --locked --no-default-features --features winuse-common/locale-zh-cn
```

其他测试会在你的电脑上做这些事：

- 不向其他机器打开网络连接。HTTP 和 OAuth 测试在测试进程内部驱动路由；少数测试会在 `127.0.0.1` 上启动一个小型服务器。
- 会启动隐藏的 PowerShell 进程，然后再结束它们。
- 少数测试会请求鼠标或键盘输入，它们能通过，是因为服务器拒绝了这些输入（只看不动、观测已过期、窗口缺失）。如果其中某个开始失败，说明它检查的防护可能已经失效，这个测试可能真的会向你的桌面发送输入。不要反复重跑它；用 `-- --skip <test name>` 跳过它，再排查原因。

## 格式化和 lint 检查

提交拉取请求之前，请运行这些命令：

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --locked --no-default-features -- -D warnings
cargo test --workspace --locked          # with DESKUSE_DATA_DIR set
cd sidecars\tsfunnel; go vet ./...; cd ..\..   # only if you changed the sidecar
```

发布脚本会以 `-D warnings` 运行 clippy，因此任何警告都会导致发布构建失败。

## 打包发布版本

`scripts\build-release.ps1` 会构建一个可分发的文件夹和一个 zip 包。它的参数：

| 参数 | 作用 |
| --- | --- |
| `-Locales` | `all`（默认）构建通用二进制文件；用逗号分隔的标签列表（例如 `ja`）构建英语加上这些语言；`en` 只构建英语 |
| `-OutDir` | 输出文件夹。默认是仓库中的 `release-artifacts\universal`（或你选择的标签），git 会忽略它 |
| `-SkipChecks` | 跳过 clippy 和测试 |
| `-SidecarExe` | 使用预先构建好的 `deskuse-tsfunnel.exe`，不再构建它 |
| `-SelfTest` | 检查脚本自身的辅助函数，然后退出，不做构建 |

一次构建会执行以下步骤：

1. 准备输出文件夹。它从不结束正在运行的进程：它会拒绝使用旧版脚本用过的输出文件夹、正在运行的 DeskUse 所用的文件夹，以及不是它自己创建的非空文件夹。只有它之前自己创建的文件夹才会被清空。
2. 针对所选语言，以 `-D warnings` 运行 clippy，并运行 `cargo test --workspace`；运行时会把 `DESKUSE_DATA_DIR` 设为它自己的临时文件夹。
3. 构建 Go 边车程序。Go 必须在 `PATH` 上（或位于仓库文件夹旁边的 `..\.toolchain\go\bin\go.exe`）；没有 Go 时脚本会停止，除非你传入了 `-SidecarExe`。
4. 用静态 C 运行时和 `--remap-path-prefix` 构建发布版二进制文件，避免嵌入你的用户路径和仓库路径。出现以下任一情况时构建会失败：任一可执行文件需要不属于 Windows 的 C 运行时 DLL；在二进制文件中发现这类路径；缺少所选的某种语言；或者发现了未包含的语言的文本。
5. 把二进制文件、边车程序、三个启动器、重命名为 `policy.sample.yaml` 的默认策略、`README_EN.txt`（以及所含语言对应的 `README_JA.txt` / `README_ZH.txt`），和用 `build-skill` 打包的 `deskuse-computer-use.zip` 技能包复制到输出文件夹。
6. 写出使用小写校验和的 `SHA256SUMS.txt`，以及 zip 包 `DeskUse-v<version>-win64-universal.zip`（单语言构建时用所选标签代替 `universal`）和对应的 `.sha256` 文件。

:::caution[运行发布脚本之前]
- 除非你传入 `-SkipChecks`，它会运行 clippy 和全部测试，测试会启动隐藏的 PowerShell 进程（[运行测试](#run-the-tests)）。
- 给它一个专用的输出文件夹；如果文件夹里有不是它创建的文件，它会拒绝清空。
- 日常开发不需要这个脚本：`cargo build` 就够了。
:::

这个脚本不会为二进制文件签名，不会构建安装程序，也不会更新版本号。

## 相关页面

- [操作指南](./index.md)
- [为开发运行第二个实例](./dev-instance.md)
- [DeskUse 的工作原理](../concepts/how-it-works.md)
- [安全模型](../concepts/security-model.md)
- [命令行参考](../reference/cli.md)
