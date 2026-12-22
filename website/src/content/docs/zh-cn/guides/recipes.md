---
title: "配方：保存有效的步骤，再次运行"
description: "让 AI 把成功的步骤用一个名称保存下来，之后一次调用就能换上别的值重新运行；你也可以在控制台中自己运行。"
sidebar:
  label: "配方"
  order: 45
---

配方（recipe）是一批步骤：所有步骤都成功之后，AI 用一个名称把它们保存下来；以后只需一次调用就能全部重新运行，步骤中留空的地方可以填入别的值。你也可以自己运行配方，不需要 AI。

第一次操作时，模型要经过好几轮，才能弄清怎样从某个程序里导出报表。第二次的步骤完全一样，只有月份不同。配方省去的就是中间那几轮。

## 保存配方

1. 让 AI 一步一步地把任务做一遍。用什么提示词都行，例如：

   ```text wrap
   In the Ledger window, export the report for March as a PDF.
   ```

2. 成功之后，请 AI 用四月再做一次，并把这些步骤保存下来：

   ```text wrap
   Do that again for April in one batch, and keep it as a recipe called "Export report". The month should be a value I can change.
   ```

   模型会带着 `save_as` 发送这些步骤。`{{month}}` 是留空的地方，`values` 说明这一次填入什么：

   ```json
   {
     "action": "batch",
     "target_window": "Ledger",
     "save_as": "Export report",
     "values": { "month": "April" },
     "steps": [
       { "action": "click", "find": "Export" },
       { "action": "type", "find": "Month", "text": "{{month}}", "clear_first": true },
       { "action": "click", "find": "Create PDF", "role": "button" },
       { "action": "wait", "find": "Export finished", "timeout_ms": 20000 }
     ]
   }
   ```

3. 查看返回结果。`saved_as` 中有这个名称，就表示配方已保存。只要有一步失败，就什么都不会保存，`note` 会说明这一点。

名称最多 60 个字符。只在大小写、空格和符号上不同的名称算同一个配方；用已有的名称保存，会替换原来的配方。

## 再次运行

说出它的名称即可：

```text wrap
Run the recipe "Export report" for May.
```

```json
{ "action": "batch", "recipe": "Export report", "values": { "month": "May" } }
```

返回结果与批量调用相同：每一步做了什么，以及一张显示最后一步结果的图片。如果配方是从[后台](./work-in-background.md)运行的批量调用保存下来的，它再次运行时仍在后台，你自己在控制台里运行时也一样；在 `recipe` 旁边写上 `background`（`true` 或 `false`）可以改变这一点。某一步失败，配方就在那里结束，除非这一步写了 `"on_fail": "continue"`。如果缺少某个值，就什么都不会运行，错误信息会写出需要哪些值。值可以是文本、数字，或者 true、false。

`status` 操作会列出各个配方、它们的步骤数和值的名称，模型由此可以知道有哪些配方。在调用中加上 `target_window`，配方就会在另一个窗口里运行，而不是保存时的那个窗口。

## 自己查看、运行或删除配方

打开[控制台](./autostart-and-tray.md#the-local-console)，进入**配方**。这里列出 AI 保存的配方，最新的排在最前面，每个都注明适用的窗口、步骤数、是否在后台运行以及保存了多久。打开这个视图期间，列表的顺序不变，指针下面的内容不会移动；新的配方先排在末尾，重新打开视图后才排到最前面。如果某一步的运行位置和整个配方不同，会单独注明，例如“在最前面，使用你的鼠标和键盘”。

- **查看：** 点击名称，会用文字列出各个步骤。**文件里的原文**一字不差地显示文件内容。
- **运行：** 填好留空的地方，例如月份，然后选择**运行**。不需要 AI。控制台会转到**实况**，你可以在那里看到正在发生什么，也可以让它停下。这些步骤的检查和评级与 AI 发来的步骤相同；加上 `--strict-approvals` 时，高风险步骤会询问你。AI 被停止、被暂停，或者开启了**只看不动**时，配方不会启动。只会运行页面上显示的步骤：如果 AI 在此期间改动或删除了这个配方，就什么都不会执行，页面会说明情况并显示新的步骤。
- **删除：** 点击垃圾桶图标的按钮，并再确认一次。删除后无法恢复。

由 AI 应用启动的 DeskUse 没有控制台。请用 `deskuse.exe serve --tunnel none --open-ui` 自己启动一个：只要两者使用同一个数据目录，看到的就是同一批配方。

## 哪些内容可以保存

| 步骤中的内容 | 是否保存 |
| --- | --- |
| `find` 以及 `role`、`near`、`nth`；`menu`；`target_window`；文本、快捷键、等待 | 是 |
| `window_control` 的 `x` 和 `y`，它们指定窗口放在哪里 | 是 |
| 控件的编号（`element_id`）、坐标、`region`、`via`、窗口句柄（`hwnd`）、`observation_id`、`session_id`、`tab_id` | 否：它们只对某一张截图或某一次运行有效。调用会在执行任何步骤之前就被拒绝。 |
| Chrome 页面中的步骤（`chrome_*`） | 否：元素的引用（`ref`）只对当时读取的那个页面有效。这样的调用同样会被拒绝。 |
| 按策略的[脱敏规则](../reference/policy.md#redaction-rules)看起来像密钥或个人数据的文本 | 否。请留空，并通过 `values` 传入文本；`values` 不会被保存。 |

和所有批量调用一样，一个配方最多 50 步。Shell、文件和文档步骤也可以包含在内。

## 配方存放在哪里

每个配方是数据目录下 `recipes` 文件夹中的一个文件（默认为 `%LOCALAPPDATA%\DeskUse\recipes`），例如 `recipe-export-report.json`。它是普通的 JSON，你可以阅读、修改，也可以复制到另一台电脑。要删除配方，在控制台中删除，或者删掉它的文件；AI 没有删除配方的操作。

使用这个数据目录的所有 AI 客户端看到的都是同一批配方。

:::caution[配方不等于批准]
配方中的任何内容都不会被信任。每一步都要通过与单个操作相同的检查和相同的策略；加上 `--strict-approvals` 时，高风险步骤会像在配方之外一样询问你。这些文件也没有受到保护：AI 可以用文件工具读取和修改它们。
:::

## 限制

- **它只会重复，不会理解。** 步骤按保存时的样子执行。如果程序显示了意料之外的内容，某一步就会失败，模型得查看屏幕后再作决定。
- **它依靠的是界面上的名称。** 程序更新后按钮改了名，或者换了显示语言，用到这些名称的步骤就会失效。
- **它不会撤销。** 配方中途停下时，之前的步骤已经执行了。再次运行会从第一步开始。
- **你可以像打断任何批量调用一样打断它。** 你动鼠标或键盘，它就在正在执行的那一步结束，也不会自行接着执行（[保持掌控](../concepts/human-control.md#human-yield)）。[在后台](./work-in-background.md)运行时，动鼠标或键盘不会让它结束，紧急停止会。
- **其他应用要等待。** 用到鼠标、键盘或窗口的配方，会一直占用桌面到结束。另一个使用 DeskUse 的应用要等它，最多 45 秒。
- **只看不动。** 开启[只看不动](../concepts/human-control.md#look-only)期间不能保存配方，运行配方时会在第一个要做出改动的步骤以 `LOOK_ONLY` 停止。如果开启时有配方正在运行，它会随之结束。

## 相关页面

- [工具参考](../reference/tools.md)：`batch` 的所有参数
- [第一次使用](../start/first-task.md#batch)：批量调用
- [哪些数据会离开你的电脑](../concepts/privacy.md#what-is-stored-on-disk)：磁盘上保存了什么
- [操作指南](./index.md)
