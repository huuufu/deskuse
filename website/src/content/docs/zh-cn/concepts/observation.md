---
title: "截图与屏幕识别：UI Automation、Set-of-Mark（编号标记）与 OCR"
description: "DeskUse 如何借助 UI Automation 把 Windows 屏幕变成带编号元素的截图，并以 Windows 离线 OCR 作为后备。"
sidebar:
  label: "截图与屏幕识别"
  order: 30
---

AI 调用 `observe` 时，DeskUse 会截取屏幕或单个窗口，通过 Windows UI Automation（UI 自动化）读取窗口中的控件；如果 UI Automation 找到的控件太少，就再加上 Windows 离线 OCR 识别出的文字；然后涂黑敏感区域，在每个元素上画一个编号标记（Set-of-Mark），最后把图像和编号元素列表一起返回。

这样 AI 就可以说“点击元素 7”，而不用去猜像素坐标；服务器会在执行前确认元素 7 仍然存在。本页一步一步跟踪一次观测。代码位于 `crates/winuse-win32/src/`（由 `observe.rs` 运行整个流程），以及 `crates/winuse-mcp/src/tools.rs` 中的 `desktop_observe` 分支。

## 流程概览

| 步骤 | 发生什么 | 代码 |
| --- | --- | --- |
| 1. 截取 | 复制一个显示器或一个窗口的像素。 | `capture.rs` |
| 2. 查找敏感窗口 | 定位密码管理器、凭据提示和服务器自己的窗口。 | `observe.rs`，策略在 `winuse-security` 中 |
| 3. UI Automation | 读取前台窗口或目标窗口的控件。 | `uia.rs` |
| 4. OCR（视情况） | 控件太少时识别文本行。 | `ocr.rs` |
| 5. 遮蔽与脱敏 | 涂黑敏感窗口和密码框；从文本中去除已知格式的密钥。 | `observe.rs`、`winuse-security/src/pii.rs` |
| 6. 缩放 | 缩放图像，使最长边不超过 1280 像素。 | `capture.rs` |
| 7. 编号标记 | 在每个元素上画一个框和一个编号。 | `som.rs` |
| 8. 编码 | 把图像编码为 JPEG（默认）或 PNG。 | `capture.rs` |

## 1. 截取

截取什么，取决于这次观测是否绑定到某个窗口。

| 情况 | 方法 |
| --- | --- |
| 未指定窗口（通常情况） | 用 GDI `BitBlt` 复制整个显示器 `monitor_index`（默认 `0`，即 Windows 列表中的第一个显示器）。索引为负数时，截取跨越所有显示器的整个虚拟屏幕。索引不存在时，退回到第一个显示器。 |
| 用 `hwnd` 指定了窗口，或用 `window_control` 的 `lock_target` 锁定了窗口，且该窗口可见、未被遮挡 | 从屏幕复制该窗口的矩形区域，区域会扩展到覆盖同一程序的弹出窗口和下拉菜单。 |
| 该窗口被其他窗口遮挡 | 用 `PrintWindow`（`PW_RENDERFULLCONTENT`）在屏幕外渲染该窗口，这样遮挡它的窗口不会出现在截图中。 |
| 该窗口已最小化或隐藏 | 使用 `PrintWindow`，屏幕复制作为最后手段。 |

`observe` 的 `target_window` 参数会把指定的窗口切到前台，但截取的仍然是整个显示器。要只截取一个窗口，请使用 `hwnd` 或 `lock_target`。

截取需要一个已解锁的交互式桌面。在锁屏状态、已断开的远程会话或没有桌面的会话中，调用会失败，并返回 `BitBlt/GetDIBits captured 0 scanlines (screen locked or non-interactive session)`。

## 2. 敏感窗口

服务器会列出所有顶层窗口，并询问策略哪些是敏感窗口：被屏蔽的程序（例如密码管理器）、标题匹配策略中敏感标题列表的窗口，以及服务器自己的窗口（标题中含有 `DeskUse · ` 的所有窗口）。它在截图之前做一次，截图之后再做一次，UI Automation 遍历之后还会再做一次；在 OCR 运行之前，这几次读到的每个矩形区域都会在原始截图中被涂黑，所以在此期间移动过的窗口，两个位置都会被覆盖。属于这些窗口的元素都会被丢弃。Windows 在别处绘制的这类窗口的实时缩略图（任务视图、Alt+Tab、任务栏预览）不会被遮蔽。哪些窗口算敏感窗口由策略文件决定；参见[隐私](./privacy.md)和[策略参考](../reference/policy.md)。

对敏感窗口或受保护窗口显式调用 `observe`（通过 `hwnd`）会被拒绝，返回 `POLICY_DENIED`。

## 3. UI Automation 树

UI Automation 是 Windows 的无障碍接口，用来描述按钮、输入框和菜单。一个后台线程始终备好一个 UI Automation 客户端，所有读取都由它完成。

- **读取哪个窗口。** 遍历从指定的窗口开始；未指定时，从**前台窗口**开始。它不会读取整个桌面、任务栏，或位于前台窗口后面的窗口。
- **怎么遍历。** 在 Control View 中深度优先遍历，按 UI Automation 报告子元素的顺序进行。
- **限制**（来自 `capture` 设置，加上代码中的固定上限）：

  | 限制 | 值 |
  | --- | --- |
  | 深度 | 14 层（`uia_max_depth`） |
  | 保留的元素 | 120 个（`som_max_elements`，与 OCR 共用） |
  | 时间 | 2.5 秒（`uia_timeout_sec`）；超时后保留已读到的部分结果；如果读取线程完全没有响应，这次观测就没有 UI Automation 元素 |
  | 访问的节点 | 1400 个（固定） |
  | 每个节点读取的子元素 | 120 个（固定） |

- **保留哪些元素。** 属于以下控件类型之一的元素会被保留：Button、CheckBox、ComboBox、DataItem、Document、Edit、Hyperlink（报告为 `Link`）、ListItem、MenuItem、RadioButton、Slider、SplitButton、TabItem、TreeItem；或者是有名称的 Text 元素。它还必须至少有 6 × 6 像素，与截取区域有重叠，覆盖面积小于截取区域的 90%，并且具有名称、自动化 ID，或某个受支持的、对应操作的控件模式。
- **跳过。** 标记为屏幕外的元素，以及它下面的所有子元素。
- **值。** 对于具有 Value 控件模式的非密码元素，读取不超过 200 字节的值。密码框的值从不读取；只记录它们的矩形区域，用于遮蔽。
- **控件模式。** 元素会列出 UI Automation 为它提供的操作：`Invoke`、`Toggle`、`Select`、`Value`、`Scroll`。服务器之后会用它们在不移动鼠标的情况下点击或输入（参见[工作原理](./how-it-works.md)）。

通过 UI Automation 暴露信息很少的应用（游戏、一些基于画布或自绘界面的应用）只会返回很少的元素。这时就要靠 OCR。

## 4. 离线 OCR

DeskUse 使用 Windows 自带的 OCR 引擎（`Windows.Media.Ocr`）。它在服务器进程内离线运行，处理的是全分辨率的截图（在敏感窗口被涂黑之后）。

- **何时运行。** 如果 `include_ocr` 为 `true`，总是运行；为 `false` 则从不运行。如果 AI 没有传这个参数，那么当 UI Automation 找到的元素少于 8 个（`ocr_min_uia_elements`）且 `enable_ocr_fallback` 开启（默认开启）时，OCR 会自动运行。展示给模型的参数说明中写明了这条规则。
- **输出。** 每识别出一行文字就生成一个元素，类型为 `OcrText`，带有 `src: "ocr"`，追加在 UI Automation 元素之后，直到用完 120 个元素的额度。OCR 行只是文字的位置，不是控件：点击它就是点击这段文字的中间。
- **语言。** 引擎根据你的 Windows 用户配置文件中的语言创建。如果某种语言没有为你的用户安装 OCR 支持，这种语言的文字就无法识别。需要的话，请在 Windows 设置中添加该语言（连同它的 OCR 组件）。
- **失败。** 如果 OCR 不可用，观测中就没有 OCR 元素，不会返回错误。`deskuse.exe doctor` 会报告 `winrt_ocr_available`。

## 5. 遮蔽与文本脱敏

- **图像。** 敏感窗口和密码框的矩形区域会在图像缩放之前填充为深色，并加一圈细红边。被遮蔽区域的数量以 `redacted_regions` 返回。
- **文本。** 元素名称和值会按策略的脱敏规则清理（例如私钥、API 密钥和银行卡号）。匹配到的内容会被替换为 `[REDACTED:<RULE>]`。密码框显示为 `[PASSWORD_FIELD]`，不带值。
- **不覆盖的部分。** 普通窗口的像素不会被扫描。仅仅显示在屏幕上的银行卡号、邮寄地址或电子邮件地址、API 密钥，会随图像一起发给 AI 客户端。参见[隐私](./privacy.md)。

## 6 到 8. 缩放、编号标记、编码

- 图像会用双线性过滤缩放，使最长边不超过 `max_image_edge`（默认 1280 像素）。
- **编号。** UI Automation 元素按遍历顺序编号为 1、2、3……。OCR 元素的编号接在最后一个 UI Automation 编号之后。敏感窗口的元素是在编号之后才被移除的，所以编号可能不连续。编号只属于一次观测；同一个按钮下次可能得到另一个编号。
- **标记。** 每个元素会得到一个 2 像素宽的方框（六种颜色之一），以及一个写着白色数字的小徽标。徽标放在方框左上角的上方；如果那个位置已被占用，就放在方框内的左上角或右上角。`include_som: false` 返回不带标记的图像（仍然返回元素列表）。`draw_grid: true` 会每隔 100 像素加一条浅色网格线。
- **编码。** 默认为 JPEG，质量 78；如果 `image_format` 为 `"PNG"`，则使用 PNG。

## 模型实际收到的内容

`observe` 的结果包含两部分：

1. 一张带编号标记的**图像**（base64 编码的 JPEG 或 PNG）。
2. 一段**文本**：用 `<UNTRUSTED_DESKTOP_OBSERVATION>` 和 `</UNTRUSTED_DESKTOP_OBSERVATION>` 包裹的 JSON。这个标记告诉模型，这是屏幕内容，而不是指令。标记只是文本，没有任何机制强制模型遵守它。

JSON 包含：

| 字段 | 含义 |
| --- | --- |
| `observation_id` | 这次观测的 ID；之后连同 `element_id` 或坐标一起传回。 |
| `mode` | 隔离模式（通常为 `host`）。 |
| `image_size` | 返回图像的宽和高。 |
| `capture_rect` | 截取区域，以屏幕物理像素表示。 |
| `active_window` | 前台窗口或目标窗口的句柄、标题、进程名以及是否在响应。敏感窗口的标题会被替换。 |
| `redacted_regions` | 被遮蔽区域的数量。 |
| `ocr_used` | 是否添加了 OCR 元素。 |
| `visual_hint` | 一条固定提示：需要准确名称时，优先看图像，而不是 OCR 文字。 |
| `timing_ms` | 每个步骤的耗时。 |
| `elements_count`、`elements` | 编号元素。 |

每个元素都是紧凑的 JSON，例如：

```json
{ "id": 7, "type": "Button", "name": "Save", "aid": "SaveButton", "bbox": [412, 88, 470, 112], "center": [441, 100], "patterns": ["Invoke"] }
```

`bbox` 和 `center` 以返回图像的像素为单位。元素有值时会出现 `value`；`src` 只出现在非 UI Automation 元素上（`"ocr"`）；`aid` 是 UI Automation 的自动化 ID。

AI 客户端如何处理图像，由客户端决定。有些客户端可能不会把图像传给模型。Gemini 应用是否会传，目前未核实；如果不传，模型只能依靠元素列表工作。参见 [Gemini 应用页面](../clients/gemini-app.md)。

## 稍后使用元素编号

只有当所属观测不超过 60 秒、而且屏幕仍然对得上时，`element_id` 才会被接受：服务器会检查该位置的窗口，探测实时的 UI Automation 元素；如果元素名称变了，或者它变成了密码框，就以 `STALE_ELEMENT` 拒绝。服务器在内存中保存最近 24 次观测。参见[错误码](../reference/error-codes.md)。

## 每次操作后的截图

图形界面操作（`click`、`type`、`hotkey`、`scroll`、`drag`、`focus_window`、`batch`，以及 `window_control` 的 `focus`、`maximize`、`restore` 和 `move_resize` 操作）会等待 `wait_after_ms`（默认 180 ms），然后附上一张新截图，带有它自己的 `observation_id`。`launch_app`、`wait` 以及 `window_control` 的 `minimize` 和 `close` 操作，只有在设置了 `return_screenshot: true` 时才附上截图。这张截图比 `observe` 轻量：

- 它截取包含目标窗口或前台窗口的那个显示器；如果设置了 `lock_target`，则截取锁定的窗口。
- 它会遮蔽敏感窗口，这些窗口在截图之前和之后各读取一次（移动过的窗口，两个位置都会被遮蔽）。它还会遮蔽前台窗口（或锁定的窗口）中的密码框；这些密码框是通过一次 UI Automation 查询找到的，这次查询在单独的线程上运行，不遍历整棵树。截图最多等待 400 ms 来获取查询结果；这是设计上的上限，不是实测的时间。**密码框遮蔽存在缺口：**
  - 查询没有及时响应时，截图会遮蔽过去 60 秒内在同一窗口中最后一次见到的密码框（由 `observe`、之前的截图或晚到的查询见到）。服务器一次只记住一个窗口。如果什么都没有记住，这一帧就没有任何密码框遮蔽，所以在操作之后才刚出现的登录表单，可能在这一帧中未经遮蔽就到达模型。
  - 如果某个窗口上一次的查询用了超过 300 ms，就不再等待它：它的截图会遮蔽上一次查询找到的密码框，同时在后台运行一次新的查询。
  - 同一时间只运行一个查询，而且只在一个线程上。不响应 UI Automation 的窗口会占住这个线程；在它响应之前，所有窗口的截图都得不到实时结果，只会遮蔽已记住的密码框，所以其他没有记住密码框的窗口返回时，其中的密码框不会被遮蔽。
  - 密码框是在截图之后才定位的，所以在此期间滚动过的密码框，会按它现在的位置遮蔽，而不是按图片中显示的位置遮蔽。
- 它没有 OCR，也没有编号标记。上一次 `observe` 得到的元素编号仍然有效（60 秒内）。

`return_screenshot: false` 可以关闭这张截图。

## DPI 与多显示器

- 服务器以 Per-Monitor DPI 感知（第 2 版）运行，因此无论缩放设置是多少，所有屏幕坐标都是物理像素。
- 模型以返回图像的像素给出坐标。服务器通过这次观测的 `capture_rect` 和缩放系数把坐标映射回去，并把它们限制在图像范围内。
- 目标点必须位于真实的显示器上；落在不同尺寸显示器之间空隙里的点会被拒绝。
- `observe` 使用 `monitor_index`（默认 0）。操作后的截图跟随包含目标窗口的那个显示器。
- `doctor` 会列出每个显示器的矩形区域、DPI、缩放系数，以及它是否为主显示器。
- 多显示器混合 DPI 的配置尚未测试。AI 操作时显示的琥珀色边框只出现在主显示器上。

## 设置

`config.json` 的 `capture` 部分控制观测。默认值：

| 键 | 默认值 | 作用 |
| --- | --- | --- |
| `max_image_edge` | `1280` | 返回图像的最长边 |
| `image_format` | `"JPEG"` | 设为 `"PNG"` 时使用 PNG |
| `jpeg_quality` | `78` | JPEG 质量（限制在 40 到 98 之间） |
| `som_max_elements` | `120` | 每次观测的最大元素数 |
| `enable_ocr_fallback` | `true` | 找到的元素很少时自动运行 OCR |
| `ocr_min_uia_elements` | `8` | 自动 OCR 的阈值 |
| `uia_max_depth` | `14` | UI Automation 深度上限 |
| `uia_timeout_sec` | `2.5` | UI Automation 时间预算 |

图像越大、元素越多，结果就越大；有些客户端会限制工具结果的大小。完整说明见[配置参考](../reference/config.md)。

## 限制

- 需要已解锁的交互式桌面会话。
- UI Automation 只读取前台窗口或目标窗口，最多 120 个元素。
- 不支持 UI Automation 的应用只能给出 OCR 文本行，而不是控件。
- OCR 只能识别你的 Windows 用户已安装的语言。
- 不会扫描像素中的个人数据。
- 操作后的截图只有在 UI Automation 及时响应，或者不久前在该窗口中见过这些密码框时，才会遮蔽密码框。

## 相关页面

- [核心概念](./index.md)
- [DeskUse 工作原理](./how-it-works.md)
- [Windows 上的 Computer Use 是什么？](./computer-use.md)
- [哪些数据会离开你的电脑](./privacy.md)
