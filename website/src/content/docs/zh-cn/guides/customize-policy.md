---
title: "自定义策略文件（policy.yaml）"
description: "编辑 policy.yaml：屏蔽应用、添加你所用语言的风险关键词、保护文件夹、限制 AI 可写入的位置。改动无需重启即可生效。"
sidebar:
  label: 自定义策略
  order: 30
---

要修改 DeskUse 允许、询问或拒绝的内容，请编辑数据目录中的 `policy.yaml` 并保存；服务器会在下一次策略检查时读取改动，无需重启。

请记住，L3 规则只在开启审批（`--strict-approvals`）时才会询问你；默认情况下 L3 操作无需确认直接执行。在默认模式下，往 L3 列表里添加模式不会带来任何变化。要在所有模式下都拦住某个操作，请把它加到 L4 列表。每个键的说明见[策略参考](../reference/policy.md)。

## 文件在哪里

- 默认：`%LOCALAPPDATA%\DeskUse\policy.yaml`。
- 使用 `--config <path>` 时：与该 `config.json` 位于同一文件夹的 `policy.yaml`。
- `config.json` 中的 `policy_path` 优先于以上两者。

`serve` 第一次启动时，服务器会根据内置默认值写出这个文件。要恢复默认，请停止服务器，删除该文件，然后重新启动服务器。

## 改动如何生效

- 在大多数策略检查之前，服务器会把文件的修改时间与上次加载的版本进行比较。保存文件后，下一个操作就会使用新规则。
- **无法解析的文件会被忽略，且没有任何提示**，之前的规则继续生效。无法编译的正则表达式会被丢弃，并在服务器日志中留下一条警告；列表中的其余条目仍然有效。
- **键名拼错或缺失不算错误。** 那个列表只是变成空的。只有五个列表会自动补回内置条目（见[无法移除的内容](#what-you-cannot-remove)）。
- 唯一会报告文件损坏的检查是重启：`serve` 会停止并报出 `failed parsing policy YAML at <path>`。

所以改完之后，如果想确认文件有效，请重启一次服务器。

## 编写模式

- 正则列表使用 Rust `regex` 语法。不支持环视（`(?=…)`、`(?<!…)`）和反向引用。
- 以 `(?i)` 开头可以忽略大小写。
- 在 YAML 双引号中，每个反斜杠要写两次：`"(?i)\\bpayroll\\b"`。在单引号中只写一次：`'(?i)\bpayroll\b'`。
- `\b`（单词边界）适用于英语和其他以空格分词的语言。不要把它用在日文或中文词语两侧；这两种语言的内置模式里都没有用它。
- 程序名按完整的小写名称匹配，包括 `.exe`。可以在任务管理器的 **详细信息**（Details）选项卡中查到程序名。
- 往列表里添加时，请保留已有条目。下面的片段只列出要添加的行；如果你用只含自己条目的列表替换原列表，其他条目就会丢失，只有那五个会被补回的列表例外。

## 常用配置示例

### 屏蔽某个应用

把程序加到 `blocked_processes`。之后它的窗口在每张截图中都会被涂黑，AI 无法在其中点击、输入、滚动、拖拽或发送快捷键，按名称启动它也会被拒绝。用 `window_control` 聚焦、最小化、移动或关闭它的窗口，同样会被拒绝。

```yaml
blocked_processes:
  # … keep the shipped entries …
  - "examplevault.exe"
```

### 按标题隐藏窗口

往 `sensitive_window_title_patterns` 添加模式。这适用于在浏览器中运行的应用，按程序名匹配的规则看不到它们。

```yaml
sensitive_window_title_patterns:
  # … keep the shipped entries …
  - "(?i)online\\s*banking"
  - "(?i)\\bpayroll\\b"
```

模式会与整个窗口标题进行匹配。对浏览器来说，窗口标题只是当前活动标签页的标题。

### 添加你所用语言的风险关键词

内置的 `high_risk_element_patterns` 在每个构建中都覆盖英语、日语和中文。开启严格审批后，点击名称匹配的控件会先询问你。要覆盖其他语言，请加入该语言的词：

```yaml
high_risk_element_patterns:
  # … keep the shipped entries …
  - "(?i)\\b(bezahlen|kaufen|jetzt\\s*kaufen|überweisen|löschen|senden|veröffentlichen)\\b"
  - "(?i)\\b(payer|acheter|supprimer|envoyer|publier)\\b"
```

旧版本写入的 `policy.yaml` 会保留创建时的关键词列表：英语加上当时那个构建的语言，不含 Submit、Buy、Remove、Install 这类较新的英语条目。加载文件时不会补回这个列表。请从发布文件夹里的 `policy.sample.yaml` 复制当前的条目，或者删除 `policy.yaml`，让服务器在下次启动时写出新的默认文件（这样你自己做的改动也会丢失）。

### 添加聊天或邮件应用

`messaging_processes` 会把该程序中的 Enter 和发送快捷键变成 L3 操作：

```yaml
messaging_processes:
  # … keep the shipped entries …
  - "examplechat.exe"
```

### 把应用加入启动允许列表

启动 `allowed_launch_apps` 中的应用是 L1。启动其他应用是 L3，只在开启严格审批时才会询问：

```yaml
allowed_launch_apps:
  # … keep the shipped entries …
  - "examplewriter"
  - "examplewriter.exe"
```

两种写法都要加，因为名称是精确比较的。以完整路径给出的目标，只有以 `.exe` 结尾，并且位于 `%ProgramFiles%`、`%ProgramFiles(x86)%` 之下或直接位于 Windows 系统文件夹中时，才算在列表内。这个列表还决定了叫停时会结束哪些程序：AI 启动的列表以外的应用，和它启动的脚本或解释器一样，会被跟踪，并在紧急停止或暂停（**暂停 AI**）时连同 AI 的 Shell 会话一起被结束。它启动的允许列表内应用会继续运行，除非启动时带有可执行文件、脚本或环回 URL 参数（或者它是带任何参数的 `explorer`）。跟踪的是服务器启动的那个进程，所以把窗口交给另一个进程的程序（例如交给一个原本就已打开的实例）可能会继续运行。`cmd`、`powershell`、`python` 等脚本解释器无论列表怎么写，都不会被视为允许列表内的应用。

### 在所有模式下拒绝某条命令

往 `deny_text_patterns` 添加模式，使它在所有模式下都成为 L4：

```yaml
deny_text_patterns:
  # … the shipped entries are re-added anyway …
  - "(?i)\\bgit\\s+push\\b"
```

这些模式也会用来检查 AI 向任何窗口输入的文本以及剪贴板写入。像 `(?i)push` 这样宽泛的模式，会让 AI 无法在文档里输入单词 “push”。

### 对更多 Shell 命令先询问（严格审批）

`high_risk_shell_patterns` 会把匹配的 Shell 命令变成 L3。例如，要在复制、下载和启动程序之前被询问：

```yaml
high_risk_shell_patterns:
  # … the shipped entries are re-added anyway …
  - "(?i)\\b(Copy-Item|copy|xcopy|robocopy|Invoke-WebRequest|iwr|Start-Process)\\b"
```

这只在使用 `--strict-approvals` 时有效。对这类命令给出的“允许同类操作”，会覆盖之后包含相同匹配词的命令，无论参数是什么。

`input_control_shell_patterns` 是针对 Shell 命令的第二个 L3 列表：发送键盘或鼠标输入、或者操控其他窗口的命令。匹配的命令每次都会询问，永远不能获得“允许同类操作”。如果你使用的某个自动化工具没有出现在内置列表中，可以在这里为它添加模式：

```yaml
input_control_shell_patterns:
  # … the shipped entries are re-added anyway …
  - "(?i)\\bmy-automation-tool\\b"
```

这两个列表都会与命令的原文匹配，也会与去掉 PowerShell 反引号和 cmd 脱字符、并解码 `-EncodedCommand` 之后的命令匹配。在运行时才拼出调用的命令，或者包含这类调用的脚本文件，不会被匹配到。

### 保护文件夹不被文件工具写入

把文件夹加到 `protected_path_prefixes`。之后通过 `fs_write`、`fs_edit` 以及 Excel 和 Word 写入器向其下任何位置写入，都会被拒绝：

```yaml
protected_path_prefixes:
  # … the shipped entries are re-added anyway …
  - "D:\\Photos"
```

Shell 命令不会对照这个列表检查。要让 Shell 也碰不到某个文件夹，请使用 Windows 权限或单独的账户（[在虚拟机中运行](./run-in-a-vm.md)）。

### 限制文件工具可写入的位置

`allowed_roots` 是 `config.json` 的键，不属于 `policy.yaml`。设置后，文件工具向这些文件夹以外的写入都会被拒绝：

```json
{
  "system_tools": {
    "allowed_roots": ["C:\\Users\\<you>\\Documents\\ai-work"]
  }
}
```

请把它合并到现有的 `config.json` 中，而不是替换整个文件，然后重启服务器：`config.json` 只在启动时读取。`allowed_roots` 不限制读取、列出文件夹、Shell 命令或 GUI 操作。

### 修改速率限制

修改现有键的值：

```yaml
max_actions_per_minute: 60
```

默认值为 300。它用来拦住原地打转的模型；一个 50 步的批量调用，会把策略评级的每一步都计入。由 2.1.1 或更早版本创建的 `policy.yaml` 会保留它原来的值 120，这样的批量调用在正常使用中就可能达到：如果操作以 `Exceeded action rate limit` 失败，请调高它。

设为 `0` 即关闭限制。计数的是由策略评级的操作，而不是每一次工具调用（[详情](../reference/policy.md#rate-limit)）。

### 修改审批时间（严格审批）

修改现有键的值：

```yaml
default_approval_timeout_sec: 120
session_grant_ttl_sec: 300
```

前者是提示等待多久后拒绝操作，后者是“允许同类操作”的临时许可持续多久。

### 添加脱敏规则

往 `pii_regex_rules` 中添加一个带 `name` 和 `pattern` 的条目。发给模型的文本中匹配到的内容会变成 `[REDACTED:<name>]`。如果模式中有名为 `mask` 的分组，只替换该分组。

```yaml
pii_regex_rules:
  # … keep the shipped entries …
  - name: "EMAIL"
    pattern: "[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\\.[A-Za-z]{2,}"
```

脱敏只作用于文本，不会改变截图。

## 无法移除的内容

每次加载文件时，下面五个列表的内置条目都会在内存中被补回，即使你已经从文件中删除了它们：

- `blocked_processes`
- `deny_text_patterns`
- `high_risk_shell_patterns`
- `input_control_shell_patterns`
- `protected_path_prefixes`

编译进程序的内置规则（磁盘和引导相关命令、灾难性的删除、裸交互式 Shell、以服务器或 Guest Agent 身份启动本程序、服务器自身的文件和控制台）完全无法通过这个文件关闭。它们列在[策略参考](../reference/policy.md#built-in-rules)中。

其余内容都可以移除，无论是有意还是误删：敏感窗口标题模式、风险关键词、聊天和邮件应用、快捷键列表、启动允许列表和脱敏规则。`enable_pii_redaction: false` 会关闭脱敏规则；服务器自身的密钥仍会被脱敏。`policy.yaml` 中的 `enable_human_yield` 和 `enable_amber_border` 两个键不起作用；请使用 `config.json` 中的 `control_guard` 键。

## AI 无法对策略做的事

- 用文件工具写入 `policy.yaml` 或 `config.json`：在所有模式下都会被拒绝。
- 运行 Shell 命令或启动程序时，命令行同时提到数据目录和 `policy.yaml`、`config.json`、OAuth 存储或 Tailscale 状态：会被拒绝。
- 在数据目录中启动 Shell：会被拒绝。
- 打开本地控制台或其 API：会被拒绝。
- 通过 Shell 或启动工具，以服务器或 Guest Agent 身份再启动一份本程序：会被拒绝。

AI 可以用 `fs_read` 读取 `policy.yaml`，从而看到你的规则。Shell 检查匹配的是文本，因此不是绝对保证；[安全模型](../concepts/security-model.md#always-denied-is-a-pattern-filter-not-a-sandbox)说明了这些限制。

## 相关页面

- [策略参考](../reference/policy.md)
- [开启审批提示](./strict-approvals.md)
- [安全模型和默认行为表](../concepts/security-model.md)
- [操作指南](./index.md)
