# DeskUse brand assets

**The mark:** an amber control border that opens at the pointer. The AI holds the screen (amber), and the frame is
never closed, because the human can take the pointer back at any moment.

## Files

| File | Use |
| --- | --- |
| `logo-mark.svg` | Full-colour symbol on its own dark tile. Works on any background. 32 px and up. |
| `logo-mark-mono.svg` | One-colour symbol, no tile, `currentColor`. Inline it to inherit `color`; through `<img>` it is black. |
| `logo-wordmark-dark.svg` / `-light.svg` | Symbol + "DeskUse" for dark / light pages. Text is outlined, no font needed. |
| `favicon.svg` | Small-size master (16 to 24 px): flat tile, 2 px border on the pixel grid, chunkier pointer. |
| `icon-16/32/48/256/512.png` | Raster exports. 16 and 48 are hand-hinted, not downscaled. |
| `icon.ico` | 16, 20, 24, 32, 48 (32-bit BMP) + 256 (PNG). Tray icon and exe icon. |
| `tokens.css` | Design tokens (`--gwu-*`): colour roles for dark and light, type, spacing, radii, shadows, motion. |
| `frame-window.svg` | Window chrome template for screenshots and diagrams. |

README header (GitHub picks the file by theme):

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
  <img src="assets/brand/logo-wordmark-light.svg" alt="DeskUse" height="56">
</picture>
```

## Palette

| Role | Dark | Light | Token |
| --- | --- | --- | --- |
| Brand amber: AI is in control | `#f59e0b` | `#f59e0b` | `--gwu-amber` (text on it: `#0b1220`) |
| Amber as text | `#fbbf24` | `#92400e` | `--gwu-amber-text` |
| Page / card / inset / overlay | `#090d16` `#111827` `#0b1120` `#1e293b` | `#f8fafc` `#ffffff` `#f1f5f9` `#e2e8f0` | `--gwu-bg`, `-raised`, `-sunken`, `-overlay` |
| Border / control border | `#1f2a44` / `#64748b` | `#d8dee9` / `#76859b` | `--gwu-border`, `--gwu-border-control` |
| Text / muted / subtle | `#e2e8f0` `#94a3b8` `#8291a7` | `#0f172a` `#475569` `#566579` | `--gwu-text`, `-muted`, `-subtle` |
| Action (fill / text) | `#2563eb` / `#60a5fa` | `#2563eb` / `#1d4ed8` | `--gwu-action`, `--gwu-action-text` |
| Success (fill / text) | `#047857` / `#10b981` | `#047857` / `#065f46` | `--gwu-success`, `--gwu-success-text` |
| Warn (fill / text) | `#c2410c` / `#fb923c` | `#c2410c` / `#9a3412` | `--gwu-warn`, `--gwu-warn-text` |
| Danger, stop (fill / text) | `#dc2626` / `#f87171` | `#dc2626` / `#b91c1c` | `--gwu-danger`, `--gwu-danger-text` |
| Logo tile / logo pointer | `#0b1220` / `#f8fafc` | same | `--gwu-ink`, `--gwu-paper` |

Every text colour passes WCAG AA (4.5:1) on every surface of its theme; the ratios are in the comments of
`tokens.css`. Fills take white text, except amber, which takes `#0b1220`. Fonts are system stacks only, with
per-language CJK fallbacks: set `lang` on `<html>` and use `var(--gwu-font-sans)` / `var(--gwu-font-mono)`.

## Clear space and minimum size

- Clear space: a quarter of the mark's height on every side (16 units of the 64-unit viewBox), also for the lockup.
- Symbol: `logo-mark.svg` from 32 px; below that use `favicon.svg`, `icon-16.png` or `icon.ico`. Never below 16 px.
- Lockup: 24 px high or more. Mono symbol: 24 px or more (it has no small-size variant).

## Do

- Keep amber for one meaning: the AI is in control. Warnings use `--gwu-warn`.
- Use the tile version on photos, light pages and busy backgrounds; the tile is part of the mark.
- Pick the lockup by background: `-dark` on dark, `-light` on light.

## Don't

- Don't recolour, rotate, outline, add glow or shadow, or close the gap in the frame.
- Don't redraw the pointer as a star, sparkle or four-pane window, or merge the mark with another logo.
- Don't set the wordmark in another font or change the Regular + Bold weight split.
- Don't put white text on amber (2.15:1), or use amber as text on light pages (use `--gwu-amber-text`).

## Window frame (`frame-window.svg`)

A 1040 x 676 canvas holding a dark window with title bar, 10 px corners and a drop shadow. Copy the file, then:

1. **Content:** the nested `<svg id="content">` is a 960 x 540 (16:9) slot with its own 0,0 origin. Replace its
   children with SVG drawing, or with `<image width="960" height="540" href="data:image/png;base64,..."/>`. An SVG
   shown through `<img>` (as on GitHub) cannot load external files, so screenshots must be inlined as data URIs.
2. **Title:** edit `<text id="title">`, or delete it. It uses a system font stack, so its width varies by OS.
3. **AI in control:** delete `display="none"` on `<g id="ai-border">` to light the amber border.

Show every framed image at the same width (830 px suits a GitHub README) so the chrome stays the same size.

Wordmark letterforms are outlined from Inter (SIL Open Font License 1.1). The symbol is original work.
