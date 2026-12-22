---
title: "Work with Excel, Word, PDF and CSV files"
description: "Let your AI client read Excel, Word, PDF and CSV files and create new .xlsx and .docx files through DeskUse, without Office installed."
sidebar:
  label: Office documents
  order: 40
---

DeskUse gives your AI client six document actions that read Excel, Word, PDF and CSV files and create new `.xlsx` and `.docx` files directly, without Microsoft Office and without opening any window.

The document actions are part of `deskuse`, the single tool that DeskUse offers over MCP (the protocol AI clients use to call tools). By default your client sees only `deskuse` and passes the action name, for example `action: "doc_excel_read"`. With `--full-tools` the same six actions also appear as separate tools, 41 tools in total. Parameters and defaults are listed in the [tool reference](../reference/tools.md).

:::caution[Writing does not ask first]
Approval prompts are off by default. Even with `--strict-approvals`, document writes never ask: the policy rates them medium risk (L2), and only high-risk (L3) actions ask. A write replaces any file that already exists at the given path. See the [security model](../concepts/security-model.md).
:::

## What each action does

| Action | Reads or writes | File types | What comes back |
| --- | --- | --- | --- |
| `doc_excel_read` | Reads one sheet | `.xlsx`, `.xlsm`, `.xls`, `.ods` | Sheet names, the sheet that was read, total rows and columns, the rows as text, a `truncated` flag |
| `doc_excel_write` | Creates a workbook | `.xlsx` | The path and the number of data rows written |
| `doc_word_read` | Reads the body text | `.docx` | Paragraph count, the text (one paragraph per line), a `truncated` flag |
| `doc_word_write` | Creates a document | `.docx` | The path and the number of paragraphs written |
| `doc_pdf_read` | Extracts text from a page range | `.pdf` | Total pages, the pages that were read, the text, a `truncated` flag |
| `doc_csv_query` | Reads and filters rows | `.csv` (UTF-8) | The header row, the number of matching rows, the rows, a `truncated` flag |

Each action takes a `path`. Use an absolute path such as `C:\Users\<you>\Documents\report.xlsx`. A relative path is resolved against the folder the server was started in, which is usually not what you expect.

### Read Excel workbooks

- Reads the first sheet unless `sheet` names another one.
- Returns at most `max_rows` rows (default 100, never more than 1,000).
- `filter_contains` keeps the first row (as the header) plus every row in which any cell contains the text. The match ignores case for Latin letters only.
- Cells come back as text. Whole numbers are shown without a decimal point. The reader asks for cell values, so you get the values Excel stored, not the formulas behind them.

### Create Excel workbooks

- Writes one worksheet. `sheet_name` sets its name (default `Sheet1`).
- `headers`, if given, become a bold first row. Each entry of `rows` becomes one row.
- A cell whose text parses as a number is stored as a number. That removes leading zeros (`007` becomes `7`) and can change long digit strings such as phone or account numbers. Ask the AI to add a letter or other non-numeric character if a value must stay text.
- Column widths are fitted to the content. There are no formulas, colors, merged cells, charts or extra sheets.
- Missing parent folders are created.

### Read Word documents

- Reads the main body of the document (`word/document.xml`). Headers, footers, footnotes and comments are not read.
- Each paragraph becomes one line. Table cells come out as separate lines, so table structure is lost. Tabs and line breaks inside a paragraph are kept.
- Returns at most `max_chars` characters (default 40,000; the server keeps the value between 512 and 200,000).
- Only `.docx` works. The older `.doc` format is not supported.

### Create Word documents

- `title`, if given, becomes a bold first paragraph. Each entry of `paragraphs` becomes one plain paragraph.
- There are no heading styles, lists, tables, images or page settings.
- Missing parent folders are created.

### Read PDF files

- Extracts the text layer of pages `start_page` to `end_page` (default: from page 1 to the last page).
- Returns at most `max_chars` characters (default 40,000; kept between 512 and 200,000).
- There is no OCR. A scanned PDF without a text layer returns little or no text. To read one, open it in a viewer and let the AI [observe the screen](../concepts/observation.md), which can use Windows OCR.

### Query CSV files

- The first row is the header row. Rows may have different numbers of cells.
- `filter_contains` keeps rows that contain the text. With `filter_column` the match is limited to that column (the column name ignores case). If no column has that name, every column is searched.
- Returns up to `limit` rows (default 100, never more than 1,000). `total_matched` counts every matching row, also those beyond the limit.
- Save the file as UTF-8. The reader skips rows it cannot parse without reporting them, and text in another encoding (for example Shift_JIS or GBK) is not valid UTF-8: expect the call to fail on such a header or rows to be missing from the result. In Excel, save as "CSV UTF-8", or read the workbook with `doc_excel_read` instead.

## Example prompts

- "Read `C:\Reports\sales.xlsx` and tell me which region had the highest total. Do not change any files."
- "In `C:\Data\customers.csv`, list the rows where the `country` column contains `Japan`."
- "Summarize pages 1 to 5 of `C:\Docs\contract.pdf`."
- "Create `C:\Reports\summary.docx` with the title 'Weekly summary' and one paragraph per finding."
- "Create `C:\Reports\totals.xlsx` with the headers Region and Total, one row per region." Then check the file before you share it.

If you want to keep an existing file, tell the AI to write to a new file name. The writers do not check whether a file exists.

## Limits

- **Writers create new, simple files.** They cannot open and edit an existing workbook or document. Changing a cell in an existing `.xlsx` or a paragraph in an existing `.docx` needs the real application (see the next section).
- **Existing files are replaced.** A write to an existing path overwrites it without asking, also with strict approvals.
- **No OCR for PDF.** Only the text layer is read.
- **Size limits.** The readers refuse a Word or spreadsheet file larger than 64 MiB, a PDF larger than 256 MiB, a zip-based file with more than 10,000 parts or parts that unpack to more than 256 MiB each or 512 MiB together, a Word text part larger than 64 MiB unpacked or nested deeper than 256 levels, and an `.xlsx`, `.xlsm` or `.xlsb` sheet whose used area (empty cells in between included) exceeds 5,000,000 cells. A CSV file can have any size, but a single row of more than 16 MiB ends the query. Each refusal is an `INVALID_PARAMS` error that names the limit, except an oversized first (header) row of a CSV file, which is reported as `INTERNAL` (`CSV header error`). A PDF is read page by page and only as far as `max_chars` needs; `extracted_pages` lists the pages that were read. `.xls` and `.ods` workbooks have no cell limit; they are parsed in full, bounded only by the file-size limit. A parser bug that panics costs the answer to that call; a stack that overflows, or memory that runs out, ends the server process.
- **Text redaction, not a privacy filter.** Cell values, document text and CSV headers and cells are scrubbed for the secret formats in the policy's redaction rules (such as private keys, API keys and card numbers) before they are returned. Everything else in the file reaches your AI client. See [privacy](../concepts/privacy.md).
- **Not marked as untrusted.** Unlike screen text, document contents are returned as plain JSON, without the `<UNTRUSTED_DESKTOP_OBSERVATION>` marker. A document can contain text that tries to instruct the model. Treat what the AI does after reading an unknown file with care.
- **Protected locations.** Reads are refused for the server's own secret files (for example `config.json`, its `config.json.tmp` save copy and the `oauth` folder in the data folder). Writes are refused under Windows system folders, for the server's own policy and configuration files, and outside `system_tools.allowed_roots` when you set it. See the [policy reference](../reference/policy.md).
- **Can be turned off.** `"system_tools": { "enable_documents": false }` in `config.json` removes all six actions; calls then fail with `POLICY_DENIED`. While the AI may [only look](../concepts/human-control.md#look-only), the two writers fail with `LOOK_ONLY`, and reading still works. See the [configuration reference](../reference/config.md).

## When to drive the real Excel or Word window instead

Use the GUI actions (`observe`, `click`, `type`, `hotkey`) on the running application when you need to:

- edit an existing file in place, keep its formatting, or add formulas, charts or styles;
- work with a file format the readers do not handle, such as `.doc`;
- read a scanned PDF (the screen observation can use offline OCR).

This takes more steps and is less exact, because the AI works from screenshots and numbered marks. It also moves your mouse and types into your windows, unless the AI [works in the background](./work-in-background.md). See [how it sees the screen](../concepts/observation.md) and [how it works](../concepts/how-it-works.md).

## Related pages

- [How-to guides](./index.md)
- [Use Chrome through its debugging port](./chrome-cdp.md)
- [Tool reference](../reference/tools.md)
- [Security model](../concepts/security-model.md)
