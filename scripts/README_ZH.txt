DeskUse
=======

DeskUse 是一个开源的 MCP 服务器，让 Gemini（网页与手机端）、Claude、ChatGPT、
Claude Code、Cursor、Codex 等 AI 客户端查看并操作一台 Windows 电脑：屏幕、鼠标和键盘、
Shell、文件、Office 文档和 Chrome。它是原生 Windows 程序，没有安装程序，也不需要另装任何
运行库：把本文件夹里的文件放在一起即可，例如 C:\Tools\deskuse（不要放进
%LOCALAPPDATA%\DeskUse，那是它的数据目录）。


文件夹里的文件
--------------

  deskuse.exe                  MCP 服务器兼命令行工具。
  deskuse-tsfunnel.exe         内置的 Tailscale Funnel 边车程序，只用于内置的公网 HTTPS 地址。
                               请和 deskuse.exe 放在同一个文件夹。
  start-deskuse.bat            在命令行窗口中启动服务器，并打开本地控制台。
  start-deskuse-tray.vbs       同上，但不显示命令行窗口（只有托盘图标）。
  start-deskuse-autostart.vbs  在托盘中静默启动服务器；开机自启动用的就是它。
  policy.sample.yaml           内置默认策略的副本，仅供参考。实际生效的策略在数据目录中生成。
  deskuse-computer-use.zip     可选的 Gemini 应用技能。
  SHA256SUMS.txt               程序、脚本、技能和说明文件的校验值。
  README_EN.txt、README_ZH.txt、README_JA.txt
                               本说明的英文、简体中文和日文版。
  LICENSE.txt、THIRD-PARTY-LICENSES-*.txt
                               许可证和第三方声明（在发布页的 zip 中）。


第一次运行
----------

这台电脑上的 AI 客户端（Claude Code、Claude Desktop、Cursor、Codex、VS Code 等），
在 PowerShell 中运行：
      cd C:\Tools\deskuse
      .\deskuse.exe connect               列出这台电脑上的 AI 客户端
      .\deskuse.exe connect claude-code   把 DeskUse 添加到其中一个
  然后重新启动该客户端。服务器由客户端启动和关闭。这种模式下没有 HTTP 服务器、没有隧道，
  也没有托盘图标和控制台。
  如果 connect 不支持你的客户端，请在它的 MCP 配置中添加一项，让它运行
      C:\Tools\deskuse\deskuse.exe serve --stdio
  遇到问题时，可以运行 deskuse.exe doctor：它会报告这台电脑的情况，不会做任何改动。

双击 deskuse.exe 或 start-deskuse.bat：
  会在 127.0.0.1:18765 启动 HTTP 服务器，显示托盘图标，并在浏览器中打开控制台（一个本地
  网页）。这种方式是给 Gemini、Claude.ai、ChatGPT 等远程客户端用的。这样启动且没有加
  --tunnel 时，服务器使用隧道模式 auto，可能把它发布到互联网上：如果 Tailscale 客户端正在
  运行，会打开该客户端的 Funnel；否则启动内置的边车程序（你登录 Tailscale 并启用 Funnel
  之后即对外公开）；如果都不行且装有 cloudflared，则打开 Cloudflare 快速隧道。远程客户端
  必须输入这台电脑上显示的 6 位配对码才能连接。只在本机使用 HTTP、不对外发布任何东西时，请用：
      deskuse.exe serve --tunnel none --open-ui

控制台、托盘菜单和对话框支持英文、简体中文和日文，默认跟随 Windows 显示语言。
要指定语言，可加上 --lang en、--lang zh-CN 或 --lang ja。AI 模型读到的内容只有英文。


默认情况下 AI 客户端能做什么
----------------------------

- 审批默认关闭。AI 会无需确认直接点击、输入、运行 Shell 命令、写文件和启动程序，
  权限与你的 Windows 账户相同。高风险操作（例如点击“删除”按钮或运行 Remove-Item）
  同样无需确认直接执行。
- --strict-approvals 只为高风险列表加上审批提示。写文件，以及不匹配任何高风险模式的
  Shell 命令，仍然无需确认直接执行（会改变 AI 客户端启动哪些程序的除外）。询问会以
  Windows 对话框的形式弹出；如果服务器是你自己启动的，也会出现在控制台里。60 秒内
  没有回应，操作就会被拒绝。
- 一小组破坏性操作始终拒绝（格式化磁盘、diskpart、删除卷影副本、用文件工具写入
  C:\Windows 或 C:\Program Files、改动服务器自己的配置和密钥）。这是基于文本模式的
  过滤，不是沙箱。
- 每次观测以及每次屏幕操作的结果都附带一张截图，发给你的 AI 客户端及其模型提供商。
  密码管理器窗口在每张截图中都会被涂黑，但 Alt+Tab、任务视图和任务栏预览里的缩略图不会。
  密码框在观测截图中会被涂黑；在操作后的截图中，
  只有 Windows 及时报告了密码框（服务器最多等待约 0.4 秒）才会被涂黑，所以操作之后才
  刚出现的登录表单，可能在那一张截图中没有被遮住。屏幕上的其他内容不会被检查是否含有
  个人信息，按原样发送。
- 请在可以放心试验的电脑上使用，用普通（非管理员）账户运行服务器；需要无人值守时，
  请用虚拟机或单独的 Windows 账户。


如何让它停下
------------

- 紧急停止：在任意窗口按 Ctrl+Alt+F12（或 Ctrl+Alt+Pause），或在控制台选择“停止”，或在
  托盘菜单中选择“紧急停止”。它会停下这个桌面上的所有 DeskUse，不管是哪个应用启动的。之后
  除状态查询外的所有工具都会被拒绝，AI 启动的 Shell 会话和被跟踪的程序会被结束，10 分钟的
  临时许可随之失效，等待中的审批请求被拒绝。要继续，请在屏幕顶部的状态条、控制台或托盘中
  选择恢复；没有用于恢复的快捷键。
- AI 正在点击或输入时，只要你动了鼠标或键盘，AI 就会松手，由你来控制。你停手 10 秒后
  （状态条会显示倒计时），AI 会自动继续。如果它继续之后 30 秒内你再次打断，它就会一直等到
  你选择恢复。如果希望它每次都等你，请把 config.json 中 control_guard 里的
  resume_after_idle_sec 设为 0（也可以在控制台的设置里改）。
- AI 在后台操作（使用你窗口后面的窗口）时，你动鼠标键盘不会让它暂停，请用紧急停止。
- 想自己操作、不让 AI 动作或观看时，在控制台选择“暂停”，或在托盘菜单中选择“暂停 AI”
  （人工接管）。它会一直持续到你恢复为止，并让临时许可失效、拒绝等待中的审批请求。
  如果只想让 AI 看、不让它改动任何东西，请选择“只看不动”。
- 由 AI 客户端启动的服务器没有控制台和托盘。由你控制时，状态条上有恢复和停止按钮；
  快捷键同样有效。
- 如果快捷键被其他程序占用，它只在 AI 工作期间以及之后的一分钟内有效。安装后请先试一次
  快捷键。
- 退出 HTTP 服务器：在托盘菜单中选择“退出 DeskUse”，或在它的命令行窗口中按 Ctrl+C。


程序没有代码签名
----------------

deskuse.exe 和 deskuse-tsfunnel.exe 没有做代码签名，Windows SmartScreen 可能显示
“Windows 已保护你的电脑”。请先把 zip 与发布页上的 SHA256SUMS 对比；确认无误后，依次选择
“更多信息”和“仍要运行”，或在 PowerShell 中解除整个文件夹的锁定：
    Get-ChildItem C:\Tools\deskuse | Unblock-File
如果开启了智能应用控制（Smart App Control），Windows 可能直接阻止这些程序，而 Microsoft
没有提供针对单个应用的例外。杀毒软件也可能报警，因为程序会截屏、发送键鼠输入并能打开
隧道；请先校验文件，再向厂商报告误报，不要关闭杀毒软件。


文档
----

  文档：            https://huuufu.github.io/deskuse/zh-cn/
  快速开始：        https://huuufu.github.io/deskuse/zh-cn/start/quickstart/
  安全模型：        https://huuufu.github.io/deskuse/zh-cn/concepts/security-model/
  SmartScreen 警告：https://huuufu.github.io/deskuse/zh-cn/help/smartscreen/
  卸载：            https://huuufu.github.io/deskuse/zh-cn/help/uninstall/
  源码、发布页和问题反馈：https://github.com/huuufu/deskuse

设置、生效的策略和已配对的客户端都保存在 %LOCALAPPDATA%\DeskUse 中，其中的密钥是
明文。请把这个文件夹当作私密数据保管：不要同步它，也不要把它附到问题反馈里。


许可证
------

MIT 许可证（LICENSE.txt）。第三方组件沿用各自的许可证（THIRD-PARTY-LICENSES-*.txt）。
本软件的一部分基于 Independent JPEG Group 的成果：
This software is based in part on the work of the Independent JPEG Group.

DeskUse 是独立的开源项目，与 Google 无关联，非官方项目，也未获得 Google 的认可或赞助。
