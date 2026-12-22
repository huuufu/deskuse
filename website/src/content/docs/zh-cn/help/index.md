---
title: "帮助"
description: "DeskUse 使用帮助：常见错误的排查步骤、常见问题解答、已知限制，以及反馈问题的渠道。"
sidebar:
  label: "概览"
  order: 0
---

遇到问题，或者某个行为让你看不明白时，从这里开始。

| 页面 | 适用情况 |
| --- | --- |
| [故障排查](./troubleshooting.md) | 你看到了错误信息或某种异常现象 |
| [常见问题](./faq.md) | 你想简短了解它是什么、需要什么、会怎么做 |
| [SmartScreen 与未签名的程序](./smartscreen.md) | 运行程序时 Windows 弹出警告 |
| [Gemini 应用连接问题](./gemini-app-connection.md) | 在 Gemini 应用中把服务器添加为自定义应用时失败 |
| [已知限制](./known-limitations.md) | 在依赖某项功能之前，你想先知道哪些不受支持 |
| [卸载](./uninstall.md) | 你想删除程序及其数据 |
| [获取帮助与反馈问题](./support.md) | 你想报告 bug 或提问 |

## 先做这几项检查

1. 运行 `deskuse.exe doctor`。它会输出一份 JSON 报告，不改动任何东西。
2. 查看本地控制台。上面显示隧道状态、MCP 地址和当前的配对码。
3. 如果每个操作都返回 `EMERGENCY_STOPPED`、`USER_CONTROL` 或 `HUMAN_TAKEOVER`，说明紧急停止、人工让位保护或人工接管正在生效。请按屏幕顶部状态条里或控制台中的**恢复**，或者在托盘菜单中选择**恢复 AI 控制**，把控制权交还给 AI。由你自己的输入引起的暂停，在无输入 10 秒后也会自行结束。
