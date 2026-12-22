# Content guide for documentation writers

How to add and edit pages on the DeskUse docs site. The site is Astro Starlight; you only write
plain Markdown. This file covers the mechanics: where files go, front matter, links, formatting, images, the FAQ
page and translations. What a page says is up to its writer and the maintainers.

## 1. Where files go

```
website/src/content/docs/
  index.mdx                 landing page (site engineer; do not edit)
  start/        Getting started            start/quickstart.md      -> /start/quickstart/
  clients/      Connect your AI client     clients/claude-code.md   -> /clients/claude-code/
  guides/       How-to guides
  concepts/     Concepts
  reference/    Reference
  compare/      Comparisons
  help/         Help                       help/faq.md              -> /help/faq/
  zh-cn/<group>/<slug>.md   Simplified Chinese translation of <group>/<slug>.md
  ja/<group>/<slug>.md      Japanese translation
website/src/assets/docs/<group>/   images used by the pages of that group
```

- One page = one `.md` file. Use `.md`, never `.mdx`.
- File names: lowercase ASCII, words joined with hyphens (`remote-access.md`). The file name is the URL.
- The sidebar is generated from the folders. A new file appears in its group automatically; no config edit.
- `<group>/index.md` is the group's overview page: a hub that links to the pages of the group. Add your page to it.
- Files and folders whose name starts with `_` are ignored by the site (use that for notes, not for pages).

## 2. Front matter

Every page starts with a YAML block. `title` is required; always add `description` too.

```md
---
title: Connect Claude Code to DeskUse
description: Add DeskUse to Claude Code over stdio with one command, then run a safe first prompt.
sidebar:
  order: 20
---

One sentence that answers the page's question.

## First section
```

| Field | Use |
| --- | --- |
| `title` | Page title, the `<h1>` and the `<title>` (" \| DeskUse" is appended). Do not write a `#` heading in the body; start sections at `##`. |
| `description` | Meta description and social-card text, 155 characters or fewer. One or two plain sentences. |
| `sidebar.order` | Position inside the group (lower comes first). Overview pages use `0`. Without it pages sort by file name. |
| `sidebar.label` | Shorter text for the sidebar, if the title is long. |
| `sidebar.badge` | Small tag in the sidebar, for example `badge: New`. |
| `faq: true` | Marks a question-and-answer page; see section 7. |
| `lastUpdated` | A date (`2026-12-03`) to override the "Last updated" date, which normally comes from git. `false` hides it. |
| `tableOfContents: false` | Hides the right-hand "On this page" list. |
| `draft: true` | Page is visible in `npm run dev` but left out of the published site. |

YAML traps: if a value contains `: ` (colon and space), `#`, or starts with a quote, `[`, `{`, `>`, `*`, `&`, `!`, `%`,
`@` or a backtick, wrap the whole value in double quotes. Example: `title: "MCP error -32000: connection closed"`.
A broken front matter block stops the whole site build.

## 3. Links

**Link to another docs page with a relative path to its `.md` file.** The site rewrites these to the right URL
(base path and language included), and the same link works when the file is read on GitHub.

```md
See [Connect Claude Code](../clients/claude-code.md).
Jump to [the stdio section](../clients/claude-code.md#local-setup-stdio).
Same folder: [Install](./install.md). Group overview: [Getting started](./index.md).
```

- Do **not** write site-absolute links such as `/start/install/` or `/deskuse/start/install/`, and do not write
  the full `https://…github.io/…` URL of our own pages. The site lives under a base path that can change; absolute
  links break.
- Do **not** write URL-style relative links such as `../clients/claude-code/`. They resolve differently on the site
  and on GitHub. Always point at the `.md` file.
- You may link to a page that is planned but not written yet; the link check lists it until the page exists.
- Heading anchors are the heading text in lowercase with spaces as hyphens and punctuation removed
  (`## Local setup (stdio)` -> `#local-setup-stdio`). They come from the **English** heading in every language:
  a translated page inherits the anchors of its English page (section 8), so links are written the same way
  everywhere. Renaming an English heading changes its anchor: search for links to it first.
- External links are ordinary Markdown links with the full `https://` URL.
- Link to the repository as `https://github.com/huuufu/deskuse` only where a page really needs the full
  address (the owner may still change; fewer hard-coded copies is better).

## 4. Text, code and tables

- Placeholders such as `<name>.<tailnet>.ts.net` must be inside backticks or a code block. Outside code,
  `<name>` is read as an HTML tag and disappears.
- Windows paths go in backticks too: `C:\Tools\deskuse\deskuse.exe`.
- Keys: `<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F12</kbd>`.
- Code blocks: always name the language (`powershell`, `cmd`, `json`, `toml`, `yaml`, `text`). A title is optional:

  ````md
  ```json title="%APPDATA%\Claude\claude_desktop_config.json"
  { "mcpServers": { "deskuse": { "command": "C:\\Tools\\deskuse\\deskuse.exe", "args": ["serve", "--stdio"] } } }
  ```
  ````

  Mark lines with `{2,4-5}` after the language, or text with `"serve --stdio"`. Every block gets a copy button.
- In a title, a backslash directly before a dot or other punctuation is dropped by Markdown
  (`title="%USERPROFILE%\.cursor\mcp.json"` is published as `%USERPROFILE%.cursor\mcp.json`). Write that backslash
  twice: `title="%USERPROFILE%\\.cursor\mcp.json"`. A backslash before a letter or digit needs nothing.
- Long lines in code blocks: `powershell` and `cmd` blocks wrap a long command inside the box (wrapped lines are
  indented; the copy button copies the original single line), so the end of a command is always visible. `json`,
  `toml`, `yaml` and `text` blocks keep their lines and scroll sideways, with a coloured edge where more is hidden.
  For a `text` block that holds a sentence (a prompt to paste into a client), add `wrap` after the language
  (` ```text wrap `) so that phones show all of it. Do not add it to diagrams or aligned output.
- Tables are GitHub-style pipe tables. Wide tables scroll sideways on phones, so keep the first column short.
- Collapsible details work: `<details><summary>Full output</summary> … </details>` (leave a blank line after
  `<summary>…</summary>` and before `</details>`).
- HTML comments (`<!-- a note for the next editor -->`) are notes for editors. The site removes them
  from the published page; they stay visible in the source on GitHub, so keep private data out of them.
- Tabs, cards and other components are not available in `.md`. Use headings (`### Local`, `### Remote`) or a table.

## 5. Asides (callout boxes)

```md
:::note
Neutral extra information.
:::

:::tip[Optional custom title]
A shortcut or recommendation.
:::

:::caution[Approvals are off by default]
Something the reader must know before acting.
:::

:::danger
Risk of data loss or of exposing the PC.
:::
```

Four types only: `note` (blue), `tip` (green), `caution` (orange), `danger` (red). Leave a blank line before and
after the block. Amber is never used for asides: on this site amber means "the AI is in control".

## 6. Images and the screenshot frame

1. Put the file in `website/src/assets/docs/<group>/` (PNG or WebP; lowercase hyphenated name; capture at 2x and
   keep it under about 400 KB). The build resizes and converts it.
2. Reference it with a relative path and real alt text:

   ```md
   ![The local console showing the MCP URL and the pairing code](../../../assets/docs/start/console.png)
   ```

   From `docs/<group>/page.md` the prefix is `../../../assets/docs/`; from a translation in
   `docs/zh-cn/<group>/page.md` it is `../../../../assets/docs/`. A path that does not exist stops the build.
3. **Window frame.** Add the title `"frame"` to wrap a screenshot in the brand window chrome (dark title bar,
   rounded corners, shadow). Use `"frame-ai"` for the same frame with the amber border, only for screenshots
   in which the AI is controlling the screen:

   ```md
   ![Excel with numbered marks on every button](../../../assets/docs/guides/excel-marks.png "frame")
   ![The amber border while the AI is typing](../../../assets/docs/concepts/amber-border.png "frame-ai")
   ```

   Crop screenshots to the window content (no title bar of their own, no desktop background) and show every
   framed image at full column width. For README graphics and diagrams that need the frame baked into the file,
   use `assets/brand/frame-window.svg` (instructions in `assets/brand/README.md`).
4. **Caption.** Put the caption in its own paragraph directly under the image, as one italic sentence
   (`*The local console after the public address is ready.*`). The site shows it as a caption: smaller, muted
   and upright. Leave a blank line between the image and the caption, and write nothing else in that paragraph.
5. **Dark theme.** The site has a dark and a light theme, and a light screenshot is a white block on the dark one. Save a second file
   with the same name plus `-dark` next to the first (`console-ready.webp` and `console-ready-dark.webp`, same pixel
   size, same content). Keep referencing the plain name in the page: the site puts both pictures in the page with
   the same alt text and shows the one that matches the reader's theme. Nothing else is needed, in any language.
   Without a `-dark` file the one picture is shown in both themes. After adding a `-dark` file for a page you did
   not edit, restart `npm run dev` to see it.
6. Remove private data before saving: real names, email addresses, Tailscale host names, tokens, pairing codes.
7. No third-party logos. Name other products in text.

## 7. FAQ pages (`faq: true`)

`help/faq.md` (and any other Q&A page) gets schema.org `FAQPage` structured data, built from the Markdown.
For that to work the page must follow this shape:

```md
---
title: Frequently asked questions
description: …
faq: true
---

One opening sentence.

## About the project

### What is DeskUse?

DeskUse is an open-source MCP server for Windows 11. …

### Is DeskUse made by Google?

No. …

## Safety

### Does it ask me before doing something risky?

Not by default. …
```

- **A question is a `##` or `###` heading that ends with a question mark** (`?` or `？`). Nothing else counts:
  not bold text, not a list item, not a heading without the question mark.
- **The answer is everything below that heading up to the next heading** of any level.
- Headings that do not end in a question mark (such as `## Safety` above) are fine for grouping; they are not
  published as questions, and text directly under them is not part of any answer.
- Write each answer so that its first sentence answers the question on its own. Keep answers to plain
  paragraphs and short lists; links and `code` are fine (they are reduced to text). Avoid tables, images and
  asides inside answers.
- Do not repeat a question on the page, and write the question the way a person would ask it.
- Translations (`zh-cn/help/faq.md`, `ja/help/faq.md`) follow the same shape and also set `faq: true`.

## 8. Translated pages

- A translation has the same group and file name under the language folder:
  `docs/start/install.md` -> `docs/zh-cn/start/install.md`, `docs/ja/start/install.md`.
- Translate `title`, `description` and `sidebar.label`. Keep `sidebar.order` and `faq` identical.
- The translation is a plain `.md` file, like the English page.
- **Keep the headings 1:1 with the English page: the same number of headings, in the same order, at the same
  levels** (`##` stays `##`, `###` stays `###`). Translate the heading text freely. Do not add, remove, merge,
  split or reorder headings, and do not turn a heading into bold text or the other way round.
- **Heading anchors are inherited from the English page.** The site gives the Nth heading of your page the
  anchor of the Nth heading of the English page, so `## 哪些操作无需确认直接执行` still has the anchor
  `#what-runs-without-asking`. Anchors are therefore the same in every language, and you never need to know
  the anchor of a translated heading.
- **Write every link exactly as in the English page**: the same relative path to the `.md` file and the same
  `#anchor`, character for character. Translate only the link text.

  ```md
  English:   See the [defaults table](../concepts/security-model.md#what-runs-without-asking).
  zh-cn:     参见[默认行为表](../concepts/security-model.md#what-runs-without-asking)。
  ```

  From a `zh-cn/` page that link opens the `zh-cn/` page (the translation if it exists, otherwise the English
  text). The same goes for links inside one page (`[…](#limits-of-stdio-mode)`): keep the English anchor.
- If the headings do not line up, the build prints `Heading anchors not inherited: <your file> does not line up
  with <English file>: …`, naming the first heading that differs, and gives that page no inherited anchors at all
  (it never guesses). `npm run check:links` then lists the page and every link that points at one of its anchors.
  Fix the heading structure; nothing else is needed. **This check is blocking in CI**: a translation whose headings
  do not line up, or any broken internal link or anchor, stops the site from being deployed.
- If the English page changes its headings later, update the translation to match: add, remove or move the same
  headings.
- Image paths need one more `../` than in the English page.
- A page without a translation is shown in English under the language's URL with an "untranslated" notice.
  The site marks such fallback pages `noindex` and leaves them out of hreflang and the sitemap automatically.
  So: do not copy an English file into `zh-cn/` or `ja/` "for later". Add the file only when it is translated.
- Sidebar group names and all interface text are already translated; you do not touch them.
- A new language is one line in `website/site.config.mjs` (`locales`) plus its folder.

## 9. Page rules the site relies on

- One-sentence answer directly under the front matter, then steps or a table.
- Exactly one topic per page; exact error strings as headings on troubleshooting pages.
- Dates in text as `2026-12-03`. "Last updated" at the bottom of each page is automatic.
- No speed numbers, testimonials, star counts or "official". State only what the code does; say "untested" when it is.
- Do not add analytics, embeds, iframes, external fonts or `<script>` tags.

## 10. Preview and checks

Needs Node.js 22.23.4 or newer (24 LTS recommended; see `.nvmrc`). From `website/`:

```powershell
npm ci
npm run dev          # live preview at http://localhost:4321/deskuse/
npm run build        # production build into website/dist (must finish without warnings)
npm run build:ci     # what CI runs: clean build, then check:seo and check:links; any failure blocks the deploy
npm run check:links  # checks every internal link and anchor in dist/, and the inherited anchors of translated pages
npm run check:seo    # checks canonical, hreflang, noindex, JSON-LD, sitemap in dist/
npm run preview      # serves dist/ at http://localhost:4321/deskuse/
```

When several people write in the same checkout at the same time, agree on who runs the build: there is one
`dist/` folder, and a build started while another is running gives confusing results.

Before you hand in a page, check by eye:

- [ ] front matter has `title` and `description`, and the YAML is valid (section 2);
- [ ] no `#` heading in the body, no `.mdx`; HTML comments (`<!-- note for editors -->`) are removed from the
      published page, but the repository is public, so nothing private in them;
- [ ] every internal link points at a `.md` file with a relative path (section 3);
- [ ] for a translation: same number, order and levels of headings as the English page, and every link target
      and `#anchor` copied unchanged from it (section 8);
- [ ] every image file exists at the path used, has alt text, and contains no private data;
- [ ] placeholders with angle brackets are inside backticks.
