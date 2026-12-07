---
title: "“Windows 已保护你的电脑”：运行未签名的程序"
description: "SmartScreen 阻止运行怎么办：DeskUse 尚未做代码签名。SmartScreen 和智能应用控制会显示什么、如何先校验下载、如何运行。"
sidebar:
  label: "SmartScreen 警告"
  order: 20
---

Windows 显示“Windows 已保护你的电脑”（英文系统中为“Windows protected your PC”），是因为 DeskUse 的程序没有做代码签名；校验过下载的文件之后，依次选择**更多信息**（More info）和**仍要运行**（Run anyway），或者在运行之前先解除文件的锁定。

## 为什么会看到这个警告

Microsoft Defender SmartScreen 会根据两个信号检查下载的程序：文件由谁签名，以及有多少人运行过这个文件且没有出问题。DeskUse 目前两样都没有：

- `deskuse.exe` 和 `deskuse-tsfunnel.exe` 没有做代码签名。签名还没有时间表。
- Microsoft 表示，对于未签名的文件，信誉“必须为文件的每个新版本重新积累，从零信誉开始”。所以每次发布新版本，这个警告都可能再次出现。

来源：Microsoft，[SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)。

这个警告并不说明程序是否有害，只说明 Windows 不认识它。

## 先校验下载的文件

在让 Windows 运行它之前，先确认这个文件就是项目发布的那个：

1. 把 zip 的 SHA-256 哈希值与发布页上的 `SHA256SUMS` 文件对比。
2. 可选：用 `gh attestation verify` 校验 GitHub 构建证明（build attestation）。

具体命令见[安装：校验下载的文件](../start/install.md#verify-the-download)。任何一项校验失败，都请删除文件，不要运行。

## 绕过 SmartScreen 运行

### 方法 1：仍要运行

1. 双击 `deskuse.exe`。
2. 出现“Windows 已保护你的电脑”时，选择**更多信息**。
3. 确认显示的应用名称是 `deskuse.exe`，然后选择**仍要运行**。

每个新版本都会从零信誉开始，所以每次更新后都可能再看到这个警告。

如果没有**仍要运行**按钮，可能是你所在组织的策略不允许。Microsoft 指出：“企业策略可能会完全禁止继续运行。”请联系你的 IT 部门。

### 方法 2：解除文件锁定

Windows 会给从互联网下载的文件加上标记，SmartScreen 检查的就是带有这个标记的文件。校验过下载的文件之后，你可以去掉这个标记。

- **文件资源管理器：** 右键单击文件，选择**属性**（Properties），在**常规**（General）选项卡中勾选**解除锁定**（Unblock），然后点**确定**（OK）。
- **PowerShell：** 一次性解除程序目录中所有文件的锁定：

  ```powershell
  Get-ChildItem C:\Tools\deskuse | Unblock-File
  ```

`Unblock-File` 会删除 `Zone.Identifier` 标记，效果和“属性”里的**解除锁定**相同。来源：Microsoft，[Unblock-File](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.utility/unblock-file)。

如果你只用 stdio 客户端，`deskuse.exe` 是客户端自己启动的，你可能根本不会看到这个对话框。SmartScreen 如何对待 AI 客户端启动的程序，尚未测试。在连接客户端之前先解除整个文件夹的锁定，就不必依赖它的表现。

## 智能应用控制

智能应用控制（Smart App Control）是 Windows 11 的一项功能，比 SmartScreen 更严格。根据 Microsoft 的文档，它：

- “会阻止未签名文件的执行，除非该文件具有正面信誉”；
- 检查范围“涵盖所有可执行文件，而不仅仅是从互联网下载的文件”；
- “无法针对单个应用绕过智能应用控制的保护”。

来源：Microsoft，[SmartScreen reputation for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) 和 [Smart App Control FAQ](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003)。

我们还没有在开启智能应用控制的情况下测试过 DeskUse。根据 Microsoft 的描述，预计它会阻止 `deskuse.exe`，在服务器为远程访问启动 `deskuse-tsfunnel.exe` 时也会阻止后者。既然 Microsoft 说没有针对单个应用的例外，而且检查覆盖所有可执行文件，就不要指望“仍要运行”或解除锁定能绕过它。

你的选择：

- **换一台电脑或使用虚拟机**，在智能应用控制关闭的环境中运行。本来虚拟机就很适合用来试用 DeskUse，见[在虚拟机或独立的 Windows 账户中运行](../guides/run-in-a-vm.md)。
- **关闭智能应用控制**：在“Windows 安全中心”应用的设置中关闭（Microsoft 的常见问题指向其中“应用和浏览器控制”部分）。这会让电脑上所有程序都失去它的保护，而不只是这一个。请先阅读 Microsoft 的 [Smart App Control FAQ](https://support.microsoft.com/windows/smart-app-control-faq-285ea03d-fa88-4d56-882e-6698afdb7003)：其中说明了这项功能在什么情况下能重新打开、什么情况下不能。
- **等待签名版本。** 目前没有时间表。

## 杀毒软件警告

即使下载的文件确实是项目发布的原版，杀毒软件也可能把 DeskUse 标记为可疑。这个程序做的一些事情，某些恶意软件也会做：

- 截取屏幕；
- 向其他程序发送鼠标和键盘输入，并监视实际的输入（以便在你使用鼠标时暂停）；
- 运行 Shell 命令；
- 可以启动一条隧道，让这台电脑能从互联网访问（`deskuse-tsfunnel.exe`）。

如果杀毒软件标记了某个文件：

1. 用 `SHA256SUMS` 和构建证明校验这个文件（见[安装：校验下载的文件](../start/install.md#verify-the-download)）。
2. 如果文件确实是原版，请向杀毒软件厂商报告误报。Microsoft Defender 请使用 [Microsoft Security Intelligence 提交门户](https://www.microsoft.com/en-us/wdsi/filesubmission)。
3. 告诉项目是哪个产品标记了哪个文件、哪个版本（见[获取帮助与反馈问题](./support.md)）。

不要为了运行 DeskUse 而关闭杀毒软件。

## 相关页面

- [安装 DeskUse](../start/install.md)
- [故障排查](./troubleshooting.md)
- [已知限制](./known-limitations.md)
- [安全模型](../concepts/security-model.md)
