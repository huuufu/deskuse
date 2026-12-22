---
title: "第一次使用：观测、点击、输入、运行命令"
description: "带你完成第一次 DeskUse 操作：看屏幕、按名称或编号点击控件、输入、等待、运行命令，并随时让 AI 停下。"
sidebar:
  label: "第一次使用"
  order: 40
---

使用 DeskUse 时，你只需用平常的话向 AI 客户端提要求；模型随后调用 `deskuse` 工具来看屏幕、按名称或编号使用控件、输入文字、运行命令，而你随时可以按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd> 让它停下。

本页假定你已经连好了客户端（见[快速开始](./quickstart.md)）。页面中的 JSON 代码块是模型发出的工具调用，方便你在客户端的工具日志里认出它们。你不需要自己输入这些内容。

:::caution[审批默认关闭]
高风险操作，例如点击“删除”或“发送”按钮、关闭窗口、运行 `Remove-Item`，都会无需确认直接执行。请先在记事本这类无关紧要的窗口里练习。如果希望这类操作先经你确认，见[严格审批模式](../guides/strict-approvals.md)。
:::

## AI 操作时你会看到什么

AI 一开始使用桌面，就会有第二个带柔和光线的指针显示它在哪里操作，屏幕边缘会发光，顶部的状态条会说明正在发生什么。你自己的指针往往留在原处。12 秒内没有任何操作，这些就全部消失。各个部分的含义见[实时浮层](../concepts/human-control.md#the-live-overlay)。

如果你想同时继续做自己的事，请在提示词里加上“在后台”，并写出窗口的名称：见[在后台工作](../guides/work-in-background.md)。

## 观测

提问：

```text wrap
Look at the screen and tell me which windows are open. Do not click anything.
```

模型会调用 `deskuse`，把 `action` 设为 `observe`（如果只要窗口标题列表，则用 `list_windows`）：

```json
{ "action": "observe" }
```

一次观测包含：

- **一张截图**，默认是第一台显示器的画面。指定了 `target_window` 时，服务器会先把该窗口切到最前面。指定窗口句柄（`hwnd`），或者模型已经用 `window_control` 锁定了某个窗口时，只截取那个窗口。找到的每个元素都有一个彩色方框和一个编号。
- **一份编号元素列表**：从 Windows UI Automation（UI 自动化）读取的按钮、输入框、列表项、链接和其他控件，每个都带有编号、类型、名称和位置。UI Automation 找到的元素少于 8 个时，Windows OCR 会把识别出的文本行作为额外的元素补充进来。
- **一个 `observation_id`**，用来标识这张截图。

UI Automation 读取最前面的窗口（或目标窗口），最多 120 个元素。图片离开服务器之前，密码管理器窗口和密码框会被涂黑。

## 说出控件的名称

提问：

```text wrap
Open the File menu in Notepad.
```

模型知道控件上写着什么，所以不必先观测，直接说出名称：

```json
{ "action": "click", "find": "File", "role": "menuitem", "target_window": "Notepad" }
```

- `find` 是控件上写的内容：它的名称、标签或文字。不区分大小写。
- `role` 把查找限定为一种控件。`near` 选出另一段文字旁边的那个，`nth` 在几个之中选出第一个、第二个或第三个。
- 如果有几个控件同样匹配，服务器一个都不点击，而是返回 `AMBIGUOUS` 和它们的列表。
- 结果中附带一张在画面稳定后截取的最新截图，并说明点到了什么、是否有变化。

## 按编号操作

有些控件没有名称，只有一个图标。观测之后，模型可以改用控件的编号：

```json
{ "action": "click", "element_id": 3, "target_window": "Notepad", "observation_id": "<id from the observation>" }
```

- `target_window` 是窗口标题或进程名的一部分。服务器会把该窗口切到最前面，确认它确实在那里，然后才点击。如果有多个窗口匹配，它会返回 `AMBIGUOUS`；如果无法把窗口切到前面，则返回 `FOCUS_FAILED`。
- 服务器会先尝试通过 UI Automation 点击，这样不会移动你的鼠标指针。做不到时，才会移动真实的指针。
- 点击之后，结果中会附带一张最新截图和一个新的 `observation_id`。

### 服务器为什么可能返回 `STALE_ELEMENT`

编号只属于某一次观测。执行操作前，服务器会确认这个元素仍然是模型当时看到的那个。出现以下情况时，它会以 `STALE_ELEMENT` 拒绝：

- 观测已经超过 60 秒；
- 元素被另一个窗口完全盖住；
- 元素已经消失，或者移动了位置、无法与其他外观相同的元素区分开；
- 它变成了密码框，或者对它的实时检查失败。

如果元素只是移动了，例如因为页面滚动了，服务器会重新找到它。

这是有意为之：模型应该重新观测，再选新的编号。

## 输入文字和按键

提问：

```text wrap
Open Notepad and type "First line", then press Enter and type "Second line".
```

```json
{ "action": "launch_app", "target": "notepad" }
```

`launch_app` 会等到程序的窗口打开，最多 5 秒，并返回这个窗口和一张截图。

```json
{ "action": "type", "text": "First line", "press_enter": true, "target_window": "Notepad" }
```

- `text` 可以是任意 Unicode 文本。
- `press_enter` 会在输入文字后按一下回车。
- 要在某个特定的输入框里输入，模型会说出它的名称：`"find": "Your name"`。文字会加在输入框原有内容的后面；`clear_first` 则会替换原有内容。
- 快捷键用 `hotkey`，例如 `{ "action": "hotkey", "keys": ["ctrl", "a"], "target_window": "Notepad" }`。
- 没有指定目标窗口时，服务器不会往显示 AI 对话的浏览器标签页（Gemini、AI Studio、Claude、ChatGPT）里输入，以免文字误入你自己的对话。

## 能绕开图形界面就绕开

在对话框里一路点下去步骤很多，每一步都可能出错。处理文件、文档和命令时，模型可以直接调用相应的操作：

| 任务 | 操作 | 示例 |
|---|---|---|
| 读取文本文件 | `fs_read` | `{ "action": "fs_read", "path": "C:\\Users\\<you>\\Documents\\notes.txt" }` |
| 搜索文件 | `fs_search` | `{ "action": "fs_search", "path": "C:\\Users\\<you>\\Documents", "pattern": "invoice" }` |
| 读取 Excel 工作表 | `doc_excel_read` | `{ "action": "doc_excel_read", "path": "C:\\Users\\<you>\\Documents\\budget.xlsx" }` |
| 运行命令 | `shell_start` | `{ "action": "shell_start", "command": "Get-ChildItem $env:USERPROFILE\\Documents" }` |

- Shell 命令默认在 PowerShell 中运行，使用你账户的权限。普通命令无需确认直接执行。删除、移动或停止某些东西的命令属于高风险，默认情况下同样无需确认直接执行。只有很短的一份清单（例如格式化磁盘）始终拒绝。
- Office 相关操作可以读取 Excel、Word、PDF 和 CSV，并新建 `.xlsx` 和 `.docx` 文件；它们不能编辑已有文档，遇到同名的已有文件会直接替换，不会询问。见[处理 Excel、Word、PDF 和 CSV 文件](../guides/office-documents.md)。
- 文件中的文字和命令输出在发给模型之前，会先对已知格式的密钥做脱敏，例如私钥和 API 密钥。

直接这样提要求就行，例如：“读一下我文档文件夹里的 `notes.txt`，总结一下。”

## 等待结果

有些事需要一点时间：页面在加载，文件在导出。模型不必猜要等多久，而是等待它预期出现的东西：

```json
{ "action": "wait", "find": "Export finished", "timeout_ms": 20000 }
```

它可以等待某个控件或某段文字、某个标题的窗口、某个文件，也可以等到画面发生变化或不再变化。加上 `gone`，则等到某样东西消失。如果没有及时等到（默认 8 秒，最多 30 秒），调用会以 `TIMEOUT` 失败。

## 批量步骤

把 `action` 设为 `batch`，就可以在一次调用里放多个步骤：最多 50 步，按顺序执行，最后返回一张截图。两步之间，服务器会等到屏幕有了反应。这张截图显示最后一步的结果：整个显示器；如果用 `lock_target` 锁定了某个窗口，或者在后台操作某个窗口，则只有这个窗口；如果最后一步是在 Chrome 里执行的，则是那个页面。只包含文件和命令的批量步骤不返回截图，除非模型要求。除非最后一步是在 Chrome 里执行的，结果里还会写明一个窗口的程序和标题：位于最前面的窗口，或者在后台操作的窗口。

```json
{
  "action": "batch",
  "target_window": "Notepad",
  "steps": [
    { "action": "type", "text": "Third line", "press_enter": true },
    { "action": "hotkey", "keys": ["ctrl", "s"] },
    { "action": "wait", "wait_for_window_title": "Save as" }
  ]
}
```

某一步失败时，批量步骤就停在那里，并返回已经执行的部分，除非这一步写了 `"on_fail": "continue"`。批量步骤不能嵌套。什么时候用批量步骤由模型决定；你可以提出要求（“一次做完这些”），但没有必要。以后还要用到的步骤，可以用一个名称保存下来：见[配方](../guides/recipes.md)。

## 停止与恢复

| 目的 | 做法 |
|---|---|
| 立即停止一切 | 按 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>（或 <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Pause</kbd>），或者在本地控制台中选择**停止**，或在托盘菜单中选择**紧急停止 (Ctrl+Alt+F12)**。这会让这个桌面上每个使用 DeskUse 的应用中的 AI 都停下。 |
| 临时打断一下 | 在 AI 点击或输入时动一下鼠标或键盘。AI 会让出控制权，你无输入满 10 秒后它再继续。它在后台做的事不会因此暂停。 |
| 主动暂停 | 在控制台中选择**暂停**，或在托盘菜单中选择**暂停 AI**。这只会暂停连接到这个 DeskUse 的客户端，不会暂停通过 stdio 自行启动 DeskUse 的客户端。 |
| 只让它看 | 在托盘菜单或控制台的**设置**视图中开启**只看不动**。之后 AI 可以查看和读取，但不会改动任何东西。它启动后仍在运行的命令会被结束。 |
| 恢复 | 按屏幕顶部状态条里或控制台中的**恢复**，或者在托盘菜单中选择**恢复 AI 控制**。没有恢复用的快捷键。 |

只有 DeskUse 另外独立运行时，才有控制台和托盘菜单。由客户端通过 stdio 启动的服务器两者都没有。

模型会看到：

- **`EMERGENCY_STOPPED`**：你按下了紧急停止。AI 启动的 Shell 会话会被结束，在你恢复之前，除状态查询外的所有操作都会被拒绝。
- **`CONTROL_RETURNED`**：你用鼠标或键盘打断了某个操作，之后已经停下。这个操作没有执行完；模型会重新查看屏幕，然后继续。
- **`USER_CONTROL`**：你正在使用电脑。可能是你一直在打字或移动鼠标，也可能是你连续两次打断了 AI，需要按**恢复**。

处于停止或暂停状态时，服务器也会拒绝截图，所以你操作时 AI 看不到屏幕。如果快捷键被其他程序占用，它只在 AI 工作期间以及之后的一分钟内能让 AI 停下。详见[保持掌控](../concepts/human-control.md)。

## 好用的提示词

第一条、第二条和第五条遵循的是服务器自己给模型的建议。所有这些都只是建议，并不是经过测试的脚本。

- **点明应用或窗口。** 说“在记事本里……”，模型就能传入 `target_window`，输入会落到正确的窗口。
- **使用屏幕上的文字。** “点击‘另存为’”比“点击第三个按钮”效果好：服务器会按名称找到控件。
- **不确定屏幕上有什么时，先让它看一眼。** 说“先看一下屏幕，然后……”，模型会在第一次点击前先做一次新的观测。
- **说明不要做什么。** “不要点击任何东西”“不要发送任何东西”“保存之前先问我”。
- **能读文件就别点界面。** “读一下这个文件……”“新建一个 Excel 文件，写入这几行……”。
- **让它检查结果。** “然后确认文字已经在那里了。”
- **让它给你指出来。** “深色模式在哪里打开？指给我看，不要点击。”AI 可以指出屏幕上的某个位置，而不去碰它。

至少在熟悉这个工具期间，请避免：

- 涉及密码、付款或双重验证码的任务。服务器拒绝操作密码管理器窗口，拒绝点击密码框，也拒绝向调用指定的密码框或拥有键盘焦点的密码框输入。这些检查有漏洞：对拥有焦点的密码框按快捷键或粘贴内容，都不受检查。模型可以用 `request_human` 操作把这一步交还给你。
- 在审批关闭的情况下，让它在你的真实数据上做没有边界的任务，例如“清理一下我的下载文件夹”。
- 让私密文档、银行网站或聊天消息开着。普通窗口里能看到的任何内容，都会以图片形式发给模型。

## 下一步

- [工具参考](../reference/tools.md)：所有操作和参数。
- [错误码](../reference/error-codes.md)：每个错误码的含义。
- [安全模型](../concepts/security-model.md)：哪些操作无需确认直接执行。
