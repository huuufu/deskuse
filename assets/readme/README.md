# README images

The film at the top of the READMEs, and the five images that they show through `<picture>`, each in a dark and a light
variant: two illustrations and three real captures.

- **Film** (`demo.webp`, `demo-zh-CN.webp`, `demo-ja.webp`): the live overlay over a sample application. See
  [The film](#the-film).
- **Illustrations** (`hero-*`, `how-it-works-*`): drawings, not screenshots. The chat panel, the "Notes" window
  and its "Save as" dialog are invented, schematic content. The sections from "Files" to "Translations" are
  about them.
- **Real captures** (`console-*`, `console-approval-*`, `consent-*`): screenshots of the product's own pages
  with staged data. See [Real captures](#real-captures) at the end, including the rule for captions.

## The film

A 12-second loop, 1280 x 800, 30 frames per second, about 0.6 MB for each language. The Chinese and the Japanese
README have their own, all others show the English one, because the program speaks English to them. The website has
the same film as video (`website/public/media/`).

It is drawn, not recorded, so it can be made again after every change of the overlay, and nobody's desktop is in it:

1. `src/live-demo/app.html` is the sample application, "Ledger", with invented customers and amounts.
   `src/live-demo/render.mjs` shows it in a browser in every state of the film and takes a picture of each.
2. The example `live_demo` of the crate `winuse-win32` plays the story: it gives the overlay the same cues that the
   tools send, lets the code that draws on the desktop draw over those pictures, and adds the person's arrow.
3. `ffmpeg` makes the animations for the READMEs, the videos for the website, and a still picture for each of them.

```
npm install playwright-core            # in any folder outside the repository
node <repo>/assets/readme/src/live-demo/render.mjs [en] [zh-CN] [ja]
```

It needs cargo, `ffmpeg` with libwebp and libx264, and Microsoft Edge (`FFMPEG` and `DEMO_BROWSER` name others).
**Rule for captions:** wherever the film is used, say that it is drawn by the overlay code of DeskUse over a sample
application. It is not a recording.

## Files

| File | Size as shown | What it shows |
| --- | --- | --- |
| `hero-dark.png`, `hero-light.png` | 830 x 467 (file: 1660 x 934) | An AI client panel with a request and two tool calls, `observe` and `click 7`. An MCP link leads to an app window inside the amber "AI is in control" border. Every control carries a numbered mark, and a pointer rests on **Save**, number 7. Three captions: sees numbered elements; clicks, types, runs commands; Ctrl+Alt+F12 stops it. |
| `how-it-works-dark.png`, `how-it-works-light.png` | 830 x 450 (file: 1660 x 900) | The path of one tool call: AI client → (stdio, or HTTPS + OAuth through an optional tunnel) → MCP server → checks → policy → desktop (see, act) or shell, files, documents, Chrome → result back to the client. The row "You" holds the emergency stop, the pause on your own input, and the console and tray. The blue circles 1 to 5 are the five steps listed under the image in the README. |
| `hero-dark.svg`, `hero-light.svg`, `how-it-works-dark.svg`, `how-it-works-light.svg` | vector | The same four images as SVG. Text is converted to outlines and colours are written as plain attributes, so they need no installed fonts: no CSS, scripts, raster data or external files. |
| `src/hero.svg`, `src/how-it-works.svg` | source | The editable sources: live text, both themes in one file. |
| `src/render.mjs` | script | Builds the eight files above from the two sources. |

The PNG files are what the README uses. Each has a transparent canvas with one rounded card (16 px radius as
shown) in the page colour of its theme, so it also reads as a panel on the other GitHub theme.

## Where the drawing simplifies the product

- **Amber border.** The hero draws it around the app window, as `assets/brand/frame-window.svg` does. The
  product draws it around the primary monitor, and only while the AI sends input.
- **Numbered marks.** Drawn in one colour (action blue) with type-set digits. The product cycles through six
  colours and uses small pixel digits. The numbers follow the element tree, not reading order, here as in
  the product.
- **The app window is dark in both themes.** Amber needs a dark surface, and it matches the brand frame.

## Rules when editing

- Amber (`#f59e0b`) means one thing: the AI is in control. It appears on the window border in the hero and
  on the outline of the "Desktop" box in the diagram, nowhere else.
- No third-party logos or product interfaces, no real names, hosts or paths, no numbers that read as
  measurements. AI clients appear as plain text.
- Every word sits in `<g id="words">` at the end of each source file. The smallest text is 14 px as shown;
  `render.mjs` stops if a label is smaller or if the font lacks a character.
- If a picture changes meaning, update its alt text in the top-level `README.md` (and in `README.zh-CN.md`
  and `README.ja.md` once they exist).

## Regenerate

The build needs Node.js (run with version 22) and five npm packages. Install them in any folder
**outside** the repository; `render.mjs` loads them from the folder you run it in.

```
mkdir gwu-media-tools
cd gwu-media-tools
npm init -y
npm install @resvg/resvg-js@2.6.2 fontkit@2.0.4 inter-ui@4.1.1 @fontsource/cascadia-mono@5.3.0 sharp@0.35.6
node <repo>/assets/readme/src/render.mjs
```

That rewrites the four `.svg` and four `.png` files in this folder and prints the size of each. Options:
`render.mjs hero` builds one image; `--out <dir>` writes somewhere else (for drafts).

What the script does: reads the dark theme from the plain rules of the source's `<style>` block and the
light theme from its `@media (prefers-color-scheme: light)` rules; outlines the text with Inter and Cascadia
Mono (both SIL Open Font License 1.1, taken from the npm packages, so no installed font matters); writes the
outlined SVG; renders that SVG at 2x; and compresses the PNG without loss. If a PNG were to exceed 300 KB it
would fall back to a 256-colour palette and say so (not needed so far, so that path is untested).

Only the PNG is needed? Any SVG renderer can rasterise the exported `*.svg` files at 1660 px wide; they
have no dependencies.

## Translations

Localized exports (`hero-dark.zh-CN.png` and so on) are not made yet. To make one, copy the source,
translate the `<text>` elements in `<g id="words">` with the terms the translated docs pages use, check that
the labels still fit their boxes, and add the CJK font files to `fontFile` in `render.mjs`.

## Real captures

The pictures of the console and of the consent page are screenshots of the product's own pages, not illustrations.

| File | Size as shown | What it shows | Used in the READMEs |
| --- | --- | --- | --- |
| `console-dark.webp`, `console-light.webp` | 830 x 520 (file: 1664 x 1040) | The live view of the console while an AI works: the desktop with the pointer of the AI, the timeline, the last pictures, and the pill with Pause and Stop. | Safety, under "Stop it, or take over" |
| `console-approval-dark.webp`, `console-approval-light.webp` | 830 x 520 (file: 1664 x 1040) | A command waits for an approval: what is going to run and where, the reason the model gives, why DeskUse asks, and the three answers. This happens only when the server runs with `--strict-approvals`; say so wherever the picture is used. | Safety, under the defaults table |
| `consent-dark.png`, `consent-light.png` | 830 x 603 (file: 1660 x 1206) | The consent page that a remote AI client opens in the browser: who is asking, what is allowed, the pairing-code field and the allow and deny buttons. | Quick start, after "From a hosted app instead" |

The pictures of the console exist in the three languages of the program (`console-dark-zh-CN.webp` and so on). The
Chinese and the Japanese README have their own, all others show the English ones, because the program speaks English
to them.

**Rule for captions.** Wherever one of these pictures is used, the caption says "real page, staged data". The
durations in the timeline are part of the story, not measurements: never repeat them in a caption, in alt text or in
the text around the picture.

**The console.** One script takes its pictures again, for the READMEs and for the website, after a change of the
page. It needs what [the film](#the-film) needs:

```
node <repo>/assets/readme/src/console/render.mjs [en] [zh-CN] [ja]
```

HTML, styles and scripts come from the real server. The example `console_stage` of the crate `winuse-mcp` tells it a
story in place of what happens on somebody's desktop: it takes no screenshots, sends no input and runs nothing. The
application is the sample one of the film. The address, the user, the folder and the pairing code are invented, and
that server is gone when the script ends. The pages on the website use two more pictures of the same run,
`website/src/assets/docs/start/console-ready*.webp` and `website/src/assets/docs/clients/console-connect*.webp`.

**The consent page** was taken from version 2.0.0, a release build, in English, and has not changed since. The client
name "Example AI client" and its return address `https://client.example` are invented, and the capturing browser
answered the page's requests itself. It is set in a drawn window frame on a rounded card, which are decoration.
