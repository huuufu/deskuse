---
title: "让 AI 自动处理 Excel、Word、PDF 和 CSV 文件"
description: "让 AI 客户端通过 DeskUse 读取 Excel、Word、PDF 和 CSV，新建 .xlsx 和 .docx，无需安装 Office。"
sidebar:
  label: Office 文档
  order: 40
---

DeskUse 为你的 AI 客户端提供六个文档操作，可以直接读取 Excel、Word、PDF 和 CSV 文件，并新建 `.xlsx` 和 `.docx` 文件，不需要 Microsoft Office，也不会打开任何窗口。

这些文档操作都属于 `deskuse`，也就是 DeskUse 通过 MCP（AI 客户端调用工具所用的协议）提供的统一工具。默认情况下，客户端只看到 `deskuse`，调用时传入操作名，例如 `action: "doc_excel_read"`。使用 `--full-tools` 时，这六个操作还会作为单独的工具出现，总共 41 个工具。参数和默认值见[工具参考](../reference/tools.md)。

:::caution[写入前不会询问]
审批提示默认关闭。即使开启了 `--strict-approvals`，文档写入也从不询问：策略把它们评为中风险（L2），而只有高风险（L3）操作才会询问。写入会替换给定路径上已存在的任何文件。见[安全模型](../concepts/security-model.md)。
:::

## 各个操作的作用

| 操作 | 读还是写 | 文件类型 | 返回内容 |
| --- | --- | --- | --- |
| `doc_excel_read` | 读取一个工作表 | `.xlsx`、`.xlsm`、`.xls`、`.ods` | 各工作表名称、实际读取的工作表、总行数和总列数、以文本形式给出的各行、`truncated` 标志 |
| `doc_excel_write` | 新建工作簿 | `.xlsx` | 路径和写入的数据行数 |
| `doc_word_read` | 读取正文 | `.docx` | 段落数、文本（每段一行）、`truncated` 标志 |
| `doc_word_write` | 新建文档 | `.docx` | 路径和写入的段落数 |
| `doc_pdf_read` | 从指定页码范围提取文本 | `.pdf` | 总页数、实际读取的页、文本、`truncated` 标志 |
| `doc_csv_query` | 读取并筛选行 | `.csv`（UTF-8） | 表头行、匹配的行数、各行、`truncated` 标志 |

每个操作都接受一个 `path`。请使用绝对路径，例如 `C:\Users\<you>\Documents\report.xlsx`。相对路径会以服务器启动时所在的文件夹为基准解析，结果通常不是你预期的位置。

### 读取 Excel 工作簿

- 默认读取第一个工作表，除非用 `sheet` 指定了其他工作表。
- 最多返回 `max_rows` 行（默认 100，上限 1,000）。
- `filter_contains` 会保留第一行（作为表头），以及任一单元格包含该文本的所有行。匹配只对拉丁字母忽略大小写。
- 单元格以文本形式返回。整数显示时不带小数点。读取器取的是单元格的值，所以你得到的是 Excel 保存的值，而不是背后的公式。

### 新建 Excel 工作簿

- 写入一个工作表。`sheet_name` 设置它的名称（默认 `Sheet1`）。
- 如果提供了 `headers`，它会成为加粗的第一行。`rows` 中的每一项成为一行。
- 文本能解析为数字的单元格会存成数字。这会去掉前导零（`007` 变成 `7`），也可能改变电话号码、账号等较长的数字串。如果某个值必须保持为文本，请让 AI 在其中加一个字母或其他非数字字符。
- 列宽会根据内容自动调整。没有公式、颜色、合并单元格、图表或额外的工作表。
- 不存在的上级文件夹会被自动创建。

### 读取 Word 文档

- 读取文档的正文部分（`word/document.xml`）。页眉、页脚、脚注和批注不会被读取。
- 每个段落成为一行。表格单元格会作为单独的行输出，因此表格结构会丢失。段落内的制表符和换行会保留。
- 最多返回 `max_chars` 个字符（默认 40,000；服务器会把这个值限制在 512 到 200,000 之间）。
- 只支持 `.docx`。不支持旧的 `.doc` 格式。

### 新建 Word 文档

- 如果提供了 `title`，它会成为加粗的第一段。`paragraphs` 中的每一项成为一个普通段落。
- 没有标题样式、列表、表格、图片或页面设置。
- 不存在的上级文件夹会被自动创建。

### 读取 PDF 文件

- 提取第 `start_page` 页到第 `end_page` 页的文本层（默认从第 1 页到最后一页）。
- 最多返回 `max_chars` 个字符（默认 40,000；限制在 512 到 200,000 之间）。
- 没有 OCR。没有文本层的扫描版 PDF 只会返回很少的文本，甚至没有文本。要读取这类文件，请在阅读器中打开它，让 AI [观测屏幕](../concepts/observation.md)，观测可以使用 Windows OCR。

### 查询 CSV 文件

- 第一行是表头行。各行的单元格数量可以不同。
- `filter_contains` 保留包含该文本的行。配合 `filter_column` 时，只在该列中匹配（列名不区分大小写）。如果没有这个名字的列，就搜索所有列。
- 最多返回 `limit` 行（默认 100，上限 1,000）。`total_matched` 统计所有匹配的行，包括超出上限的行。
- 请把文件保存为 UTF-8。读取器会跳过无法解析的行，并且不报告；其他编码（例如 Shift_JIS 或 GBK）的文本不是有效的 UTF-8，因此预计会出现两种情况：表头是这种编码时调用失败，或者结果中缺少部分行。在 Excel 中请另存为“CSV UTF-8”格式，或者改用 `doc_excel_read` 读取工作簿。

## 示例提示词

- “读取 `C:\Reports\sales.xlsx`，告诉我哪个地区的总额最高。不要修改任何文件。”
- “在 `C:\Data\customers.csv` 中，列出 `country` 列包含 `Japan` 的行。”
- “总结 `C:\Docs\contract.pdf` 的第 1 到 5 页。”
- “创建 `C:\Reports\summary.docx`，标题为‘每周总结’，每条发现单独一段。”
- “创建 `C:\Reports\totals.xlsx`，表头为‘地区’和‘总计’，每个地区一行。”然后在分享之前先检查这个文件。

如果你想保留现有文件，请让 AI 写入一个新的文件名。写入器不会检查文件是否已存在。

## 限制

- **写入器只能新建简单文件。** 它们无法打开并编辑现有的工作簿或文档。要修改现有 `.xlsx` 中的某个单元格或现有 `.docx` 中的某个段落，需要使用真正的应用程序（见下一节）。
- **现有文件会被替换。** 写入已存在的路径会直接覆盖，不会询问，开启严格审批时也是如此。
- **PDF 没有 OCR。** 只读取文本层。
- **大小限制。** 读取器会拒绝以下文件：大于 64 MiB 的 Word 或电子表格文件；大于 256 MiB 的 PDF；部件超过 10,000 个，或者单个部件解压后超过 256 MiB、全部部件合计超过 512 MiB 的 zip 格式文件；解压后大于 64 MiB 或嵌套超过 256 层的 Word 文本部件；以及已用区域（包括中间的空单元格）超过 5,000,000 个单元格的 `.xlsx`、`.xlsm` 或 `.xlsb` 工作表。CSV 文件大小不限，但单行超过 16 MiB 会让查询中止。每次拒绝都是一个说明了具体限制的 `INVALID_PARAMS` 错误，只有一个例外：CSV 文件的第一行（表头行）过大时，报告为 `INTERNAL`（`CSV header error`）。PDF 按页读取，只读到满足 `max_chars` 为止；`extracted_pages` 列出实际读取的页。`.xls` 和 `.ods` 工作簿没有单元格数量限制；它们会被完整解析，只受文件大小限制的约束。解析器的缺陷如果引发 panic，只影响这一次调用的结果；栈溢出或内存耗尽则会结束服务器进程。
- **这是文本脱敏，不是隐私过滤器。** 单元格值、文档文本以及 CSV 的表头和单元格，在返回之前会按策略的脱敏规则清除其中列出的密钥格式（例如私钥、API 密钥和银行卡号）。文件中的其余内容都会到达你的 AI 客户端。见[隐私](../concepts/privacy.md)。
- **没有标记为不可信内容。** 与屏幕文本不同，文档内容以普通 JSON 返回，不带 `<UNTRUSTED_DESKTOP_OBSERVATION>` 标记。文档中可能含有试图指挥模型的文字。AI 读取来历不明的文件之后做的事情，请谨慎对待。
- **受保护的位置。** 服务器自身的密钥文件（例如数据目录中的 `config.json`、保存它时写入的副本 `config.json.tmp`，以及 `oauth` 文件夹）拒绝读取。Windows 系统文件夹之下、服务器自身的策略和配置文件，以及设置了 `system_tools.allowed_roots` 时其范围以外的位置，都拒绝写入。见[策略参考](../reference/policy.md)。
- **可以关闭。** 在 `config.json` 中设置 `"system_tools": { "enable_documents": false }` 会移除全部六个操作；之后的调用会以 `POLICY_DENIED` 失败。开启[只看不动](../concepts/human-control.md#look-only)期间，两个写入操作会以 `LOOK_ONLY` 失败，读取仍然可用。见[配置参考](../reference/config.md)。

## 什么时候改为操作真实的 Excel 或 Word 窗口

需要做以下事情时，请对运行中的应用程序使用 GUI 操作（`observe`、`click`、`type`、`hotkey`）：

- 原地编辑现有文件、保留其格式，或添加公式、图表、样式；
- 处理读取器不支持的文件格式，例如 `.doc`；
- 读取扫描版 PDF（屏幕观测可以使用离线 OCR）。

这样需要更多步骤，也不够精确，因为 AI 依据的是截图和编号标记。它还会移动你的鼠标，并在你的窗口中输入，除非 AI [在后台工作](./work-in-background.md)。见[截图与屏幕识别](../concepts/observation.md)和[工作原理](../concepts/how-it-works.md)。

## 相关页面

- [操作指南](./index.md)
- [通过调试端口使用 Chrome](./chrome-cdp.md)
- [工具参考](../reference/tools.md)
- [安全模型](../concepts/security-model.md)
