---
title: "Computer Use 是什么？让 AI 操作 Windows 电脑的原理"
description: "Computer Use 指 AI 模型通过截图、鼠标和键盘操作电脑。本文介绍它在 Windows 上如何工作，以及与 RPA、Playwright 的区别。"
sidebar:
  label: "Computer Use 是什么？"
  order: 10
---

Computer Use（让 AI 操作电脑）是指 AI 模型像人一样操作电脑：看屏幕，决定下一步做什么，然后点击、输入或按键，一步一步做下去，直到任务完成。

模型不需要它所操作的应用提供 API，它用的就是人用的那套界面。在 Windows 上，这意味着操作真实的桌面应用，例如 Excel、设置、安装程序或企业内部的业务软件，用的是真实 Windows 会话里的鼠标和键盘。

## 循环：观测、决策、执行、检查

所有 Computer Use 系统都在运行同一个四步循环。

1. **观测。** 由某个组件捕获屏幕的当前状态：一张截图、屏幕上控件的列表，或者两者都有。
2. **决策。** 模型结合任务读取这次观测，选出一个操作，例如“点击‘保存’按钮”或“输入文件名”。
3. **执行。** 电脑上的某个组件执行这个操作：一次鼠标点击、一串按键、一次滚动。
4. **检查。** 循环再观测一次，看操作是否生效，再由模型决定下一步。很多工具执行操作后会一并返回新截图，这样观测和检查就合成了一步。截图的时机要对：截得太早，刚打开的菜单还不在画面里。

这个循环涉及三个部分，它们往往来自不同的厂商：

| 部分 | 作用 | 例子 |
|---|---|---|
| 模型 | 读取观测，选择下一个操作 | Claude、GPT、Gemini |
| AI 客户端 | 运行循环：把观测发给模型，再把模型选出的操作传下去 | Claude Desktop、Claude Code、Cursor、Codex、Gemini 应用 |
| 电脑上的工具 | 捕获屏幕，并在这台机器上执行操作 | AI 应用的内置功能，或 MCP 服务器这样的独立程序 |

观测中的截图和屏幕文字会发送给模型提供商。循环运行期间，屏幕上能看到的任何内容都可能离开这台电脑。

## AI 如何看 Windows 屏幕

要把 Windows 屏幕变成模型可以据此操作的信息，常见的方法有三种。大多数工具会把它们结合起来用。

| 来源 | 模型得到什么 | 擅长 | 限制 |
|---|---|---|---|
| **像素**（截图） | 屏幕的图像 | 任何可见的内容，包括画布、游戏和远程桌面窗口 | 模型得自己判断东西在哪里；坐标可能点偏；图像中可能含有隐私数据 |
| **UI Automation 树** | 控件列表，包含名称、类型和位置，读取自 [Windows UI Automation](https://learn.microsoft.com/en-us/windows/win32/winauto/entry-uiauto-win32)（UI 自动化），也就是屏幕阅读器所用的无障碍 API | 按钮和输入框的准确名称；不移动鼠标就能操作控件 | 不暴露 UI Automation 的应用（部分游戏、自绘界面或远程界面）只返回很少的控件，甚至一个都没有 |
| **OCR**（文字识别） | 从像素中识别出的文本行及其位置 | 没有无障碍数据的应用 | 得到的是文字，不是控件；只能识别 OCR 引擎已安装的语言 |

**编号标记**把图像和列表联系起来。工具在截图中的每个控件上画一个小编号，并在列表中返回同样的编号。这样模型就可以说“点击 7”，而不用去猜像素坐标。这种技术叫作 Set-of-Mark 提示（[Yang et al., 2023](https://arxiv.org/abs/2310.11441)）。

**名称**则连看都省了。模型知道控件上写着什么时，可以直接要“保存按钮”，由工具在 UI Automation 树或屏幕文字中找到它。这样只要一步，而不是两步：点击之前不必先读一张图。它只适用于有名称的东西；如果有几个名称相同，工具必须明确指出来。

在 Windows 上执行操作有两种方式。**真实输入**会移动真实的鼠标光标并发送按键，和你亲手使用鼠标键盘完全一样。**UI Automation 的控件模式**则请控件自己执行操作（“调用这个按钮”“设置这个输入框的值”），不会移动你的光标，但只对支持它的控件有效。如果工具只使用第二种方式，再加上 Windows 由输入转换成的那种消息，就可以在你窗口后面的窗口里工作，你可以继续使用自己的窗口。

## Computer Use、RPA、浏览器自动化与 API

Computer Use 是在电脑上实现自动化的几种方式之一。它们解决的是不同的问题。

| 方式 | 每一步怎么定 | 适用范围 | 什么时候用 |
|---|---|---|---|
| **应用的 API 或命令行** | 程序调用有文档的函数 | 仅限厂商开放的功能 | API 或 CLI 能覆盖这项任务时。这是最可预测的方式。 |
| **浏览器自动化**（例如 [Playwright](https://playwright.dev/)） | 脚本或智能体从内部驱动浏览器 | 仅限网页 | 整个任务都在浏览器里完成时。 |
| **RPA**（机器人流程自动化） | 由人提前录制或编写步骤 | 桌面应用和 Web 应用 | 步骤每次都一样，并且必须无人值守运行时。 |
| **Computer Use** | 模型一边看屏幕一边选择每一步 | 人能操作的任何应用 | 任务每次都不一样，或者没有 API 时。它会比脚本更慢，结果也更难预测。 |

与 RPA 的主要区别在于由谁来决定。RPA 机器人按固定脚本执行，屏幕一变就会出错。Computer Use 模型则根据看到的内容决定每一步。这让它更灵活，也更难预测：模型可能看错屏幕，也可能听从屏幕上出现的指令。

## 哪些产品在 Windows 上提供 Computer Use

目前能在 Windows 上使用的 Computer Use 产品有四类。关于其他厂商的信息最后核对于 2026-12-03，最新条款请以链接页面为准。

### 内置在 AI 应用中

- **Claude Desktop。** Anthropic 的帮助页面说明，Computer Use 可在 macOS 和 Windows 版 Claude Desktop 应用中使用，位于 Cowork 和 Claude Code 中，面向 Pro、Max 和 Ultra 套餐；在 Team 和 Enterprise 套餐中它处于 beta 阶段，默认关闭，需要所有者开启。Claude 会按应用逐个请求权限。（[Anthropic 帮助](https://support.claude.com/en/articles/14128542-let-claude-use-your-computer)）
- **ChatGPT 桌面应用（Codex）。** OpenAI 的页面说明，Computer Use 可在 macOS 和 Windows 版 ChatGPT 桌面应用中使用，限受支持的地区，条件是你在应用中使用 ChatGPT Work 或 Codex。在 Windows 上，它在当前活动的桌面上运行，工作期间会接管鼠标光标和键盘。（[OpenAI 文档](https://learn.chatgpt.com/docs/computer-use)）
- **Gemini 应用。** Google 2026-11-19 的版本说明介绍了 Gemini 应用中**面向 Mac** 的 Computer Use。版本说明中尚未宣布 Windows 版。（[Gemini 版本说明](https://gemini.google/release-notes/)）

这些都是第一方功能，除了开启之外不需要任何设置。每一个都只能在它自己的应用里使用。[内置 Computer Use 与 MCP 服务器对比](../compare/built-in-computer-use.md)详细比较了它们。

### 模型 API 中的 Computer Use 工具

Anthropic 的 [computer use 工具](https://platform.claude.com/docs/en/agents-and-tools/tool-use/computer-use-tool)和 Google 的 [Gemini API Computer Use](https://aistudio.google.com/docs/computer-use) 让开发者构建自己的智能体。模型返回操作；由你的应用运行循环、截取屏幕，并在你控制的环境中执行操作。Anthropic 建议使用专用的、权限最小化的虚拟机或容器。

### MCP 服务器

MCP 服务器是向 AI 客户端提供工具的独立程序。MCP 即 [Model Context Protocol](https://modelcontextprotocol.io/)（模型上下文协议），是 AI 客户端调用工具所用的协议。Computer Use 类 MCP 服务器负责循环中“电脑上的工具”这一部分，任何 MCP 客户端都能使用它：Claude Code、Cursor、Codex 等编程智能体，以及一些云端应用。

| 项目 | 平台 | 对比 |
|---|---|---|
| [Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | Windows 10 和 11 | [DeskUse 与 Windows-MCP 对比](../compare/windows-mcp.md) |
| DeskUse（本项目） | Windows | 本站其他页面 |
| [clawdcursor](https://github.com/AmrDab/clawdcursor)、[agent-desktop](https://github.com/vercel-labs/agent-desktop)、[Cua Driver](https://github.com/trycua/cua) | Windows、macOS 和 Linux | [跨平台工具](../compare/cross-platform-tools.md) |

还有很多小型项目。[对比](../compare/index.md)页面有一张注明了核对日期的功能对比表。

### 拥有独立电脑的智能体

有些项目给智能体一台单独的虚拟机或容器来工作，而不是使用你自己的桌面。Anthropic 的[参考实现](https://github.com/anthropics/claude-quickstarts/tree/main/computer-use-demo)在 Docker 中运行一个 Linux 桌面。这是最安全的安排，因为出了错也只影响虚拟机内部；但除非你把应用和文件放进去，智能体看不到你真实电脑上的应用和文件。

## MCP 服务器处在什么位置

MCP 服务器把工具和 AI 客户端分开了。这在两个方向上都会带来影响。

- **一个工具，多个客户端。** 同一个服务器可以配合你用的所有 MCP 客户端，你可以更换模型，而不用改变控制电脑的方式。
- **不止于屏幕。** 服务器可以在鼠标和键盘之外，再提供 Shell、文件工具或文档读取器，这样模型不必每一步都在图形界面里点来点去。
- **可以远程使用。** 通过 HTTPS 提供 MCP 的服务器，不仅同一台电脑上的程序能连接，运行在厂商云端的 AI 应用也能访问。
- **由你负责。** 你要自己安装、保持更新，并决定它可以做什么。内置功能则由 AI 应用的厂商负责维护、支持和安全。

DeskUse 就是这样一款面向 Windows 的服务器。它结合了前台窗口或目标窗口的 UI Automation 列表（最多 120 个元素）、带编号标记的截图，以及在 UI Automation 元素很少时使用的 Windows 自带离线 OCR。也可以直接用控件上的文字指定控件，不必事先观测；每次操作都会返回一张截图，在画面稳定之后截取。点击控件或向控件输入时，它会先尝试 UI Automation 的控件模式，不行再退回到真实输入；按坐标点击、快捷键和拖拽使用真实输入，除非 AI [在后台工作](../guides/work-in-background.md)。操作期间，它会在屏幕上画出自己正在做什么；操作进行中你碰一下鼠标，它就让出控制权。它的限制也是介绍的一部分：OCR 只能识别你的 Windows 用户已安装的语言，屏幕必须处于解锁状态，而且高风险操作的审批提示默认关闭。[DeskUse 工作原理](./how-it-works.md)和[截图与屏幕识别](./observation.md)介绍了细节。

## 一段话说清风险

Computer Use 智能体以你账户的权限在你真实的桌面上操作。它可能点错按钮，删除或发送某些东西，或者听从它在网页、文档中读到的指令（提示注入）。屏幕上能看到的任何内容都可能以图片形式发给模型提供商。各厂商和项目都加了防护措施（权限提示、屏蔽应用、停止键、拒绝某些操作的规则），但其中没有一项是沙箱。请在你可以放心试验的机器或账户上使用 Computer Use，关掉不想让模型看到的内容，并在它工作时守在旁边。具体到 DeskUse，请阅读[安全模型](./security-model.md)、[威胁模型](./threat-model.md)以及[如何在虚拟机中运行](../guides/run-in-a-vm.md)。

## 相关页面

- [快速开始](../start/quickstart.md)：把 AI 客户端连接到你电脑上的 DeskUse。
- [对比](../compare/index.md)：DeskUse 与其他 Computer Use 工具的比较。
- [用 Gemini 应用控制你的 Windows 电脑](../clients/gemini-app.md)：远程配置方法，以及谁可以使用。
