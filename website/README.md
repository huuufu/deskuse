# DeskUse website

The documentation site and landing page: [Astro](https://astro.build) 7 with [Starlight](https://starlight.astro.build),
static output, published to GitHub Pages by `.github/workflows/docs.yml`.

Writing pages? Read [CONTENT_GUIDE.md](./CONTENT_GUIDE.md). This file is for whoever maintains the site itself.

## Run it

Needs Node.js 22.23.4 or newer (24 LTS recommended; `.nvmrc` says 24).

```powershell
cd website
npm ci
npm run dev           # http://localhost:4321/deskuse/
npm run build         # static site in dist/
npm run preview       # serve dist/
npm run check:seo     # canonical, hreflang, noindex, sitemap, JSON-LD checks on dist/
npm run check:links   # internal links, anchors and assets in dist/; inherited heading anchors on translated pages
npm run build:ci      # what CI runs: clean build (--force) + check:seo + check:links, all blocking
```

To build next to another build of the same checkout without sharing its output or its cache (a review, an
experiment), give the build its own folders and point the checks at them:

```powershell
$env:GWU_CACHE_DIR = 'D:\tmp\gwu-cache'                     # Astro cache folder for this build only
npm run build -- --force --outDir D:\tmp\gwu-dist           # the sitemap step reads the pages from this folder
node scripts/check-seo.mjs --dist D:\tmp\gwu-dist
node scripts/check-links.mjs --dist D:\tmp\gwu-dist
```

## Where things are

```
site.config.mjs            site identity, languages, doc groups, demo media   <- edit this, not copies
astro.config.mjs           Starlight, sitemap, llms.txt, Markdown link rewriting
src/content/docs/          pages (Markdown); index.mdx = landing page; zh-cn/ and ja/ = translations
src/content/i18n/          extra interface strings (footer) per language
src/i18n/landing/          landing-page copy per language (en.ts, zh-cn.ts, ja.ts)
src/components/landing/    Landing.astro (page), DemoMedia.astro (hero illustration / media slot)
src/components/overrides/  Starlight component overrides (page title, footer)
src/route-data.ts          <head> logic: hreflang, noindex for fallbacks, Open Graph, JSON-LD, last updated
src/lib/                   content scan, relative .md link rewriting, inherited heading IDs, HTML-comment removal, FAQ extraction
src/styles/                brand.css (imports ../assets/brand/tokens.css), theme.css, docs.css, landing.css
src/pages/                 robots.txt and the 404 page
public/                    favicon and icons (copied from ../assets/brand by scripts/sync-brand.mjs), og/ images, media/
scripts/                   sync-brand, check-seo, check-links, render-social
```

## Site identity: one file

`site.config.mjs` holds the origin, the base path, the repository slug, the product name and the licence.
Canonical URLs, hreflang, the sitemap, Open Graph URLs, JSON-LD, "Edit page" links, GitHub links, `robots.txt`
and `llms.txt` are all derived from it.

### Move to a custom domain

1. In `site.config.mjs` set `origin` to the domain and `base` to an empty string:

   ```js
   origin: 'https://www.example.com',
   base: '',
   ```

2. Create `public/CNAME` containing only the host name (`www.example.com`). GitHub Pages reads it on every deploy.
3. Point DNS at GitHub Pages (a `CNAME` record for `www` to `<owner>.github.io`; for an apex domain the `A`/`AAAA`
   records GitHub documents) and verify the domain in the GitHub account settings before switching, to prevent takeover.
4. In the repository: Settings -> Pages -> Custom domain, then enable "Enforce HTTPS".
5. Run `npm run build:ci` and check the output. The social images do not need to be regenerated (they contain no URL).
6. With a custom domain `robots.txt` is finally served from the host root and takes effect (see below), and
   Search Console can use a Domain property.

### Move to another owner or repository name

Change `repo` (and `origin` / `base` if the Pages address changes, for example `https://<owner>.github.io` and
`/<repo>`). No component, script, style or config file contains the owner, the repository name or the base path.
Documentation pages do where they tell readers where to download or report something: search
`src/content/docs/` and `CONTENT_GUIDE.md` for the old `github.com/<owner>/<repo>` and replace it. Every URL of
the site changes with the base path, so decide this before launch.

### Rename the product

`name`, `binary` and `license` in `site.config.mjs` feed the header, footer, titles, JSON-LD, llms.txt and the
landing-page copy. Documentation pages mention the name in their own text and front matter; those need a
search-and-replace in `src/content/docs/`. The logo files come from `../assets/brand/`.

## Languages

English is served at the site root; `zh-cn` and `ja` are locales. All three are defined in `locales` in
`site.config.mjs`.

Add a language:

1. Add one line to `locales`, for example `ko: { label: '한국어', lang: 'ko', og: 'ko_KR' }`.
2. Create `src/content/docs/ko/` and put translated pages in it (same paths as the English pages), starting
   with `index.mdx` copied from `ja/index.mdx`.
3. Optional: `src/i18n/landing/ko.ts` (landing copy; English is used until it exists), group labels under
   `groups[].label.ko`, `src/content/i18n/ko.json` (footer strings), and `npm run social` for `public/og/ko.png`.

Heading anchors are the same in every language: `src/lib/inherit-heading-ids.ts` wraps the docs loader
(`src/content.config.ts`) and gives each translated page the heading IDs of its English page, by position. It runs
on every content sync, so a renamed English heading reaches translations that did not change. A translation whose
headings do not line up (number, order, levels) inherits nothing; the build warns `Heading anchors not inherited: …`
with the file and the first mismatch, and `npm run check:links` fails on it. CI runs that check as a blocking step
(`build:ci`), so a broken internal link or a mismatched translation stops the deploy. Translations must be `.md`
files.

Pages that are not translated yet are served in English under the language's URL. For those fallback pages the
site sets `<meta name="robots" content="noindex, follow">`, keeps a self-referencing canonical, emits no hreflang,
and leaves them out of the sitemap and out of the hreflang sets of the translated versions. This is decided in
`src/route-data.ts` from the content collection; the sitemap repeats the decision by reading the built HTML.
`npm run check:seo` verifies it, including hreflang reciprocity.

## Demo media on the landing page

The hero shows the clip that `demoMedia` in `site.config.mjs` names, in `public/media/`, with one for each language.
The clips are drawn, not recorded: `../assets/readme/src/live-demo/render.mjs` makes them together with the
animations of the READMEs ([how](../assets/readme/README.md#the-film)). They play without sound in a loop, and stand
still for people who have asked for less motion. The alt text and the line below are `demo.mediaAlt` and
`demo.mediaCaption` in `src/i18n/landing/*.ts`.

With `src: null` the hero shows an illustration instead (`src/components/landing/DemoMedia.astro`, the README hero
redrawn in HTML and CSS, so it can be translated and keeps 14 px text at every width).

## Social images

`../assets/social-preview.html` is the source of `../assets/social-preview.png` (1280 x 640, upload it under
repository Settings -> Social preview) and of `public/og/<locale>.png` (1200 x 630). The texts come from the
landing dictionaries: `meta.ogTagline` and `meta.ogSub` beside the picture, `demo.*` for the words inside the
window. The picture is the app window of the README hero (`../assets/readme/`), drawn by the same rules
(one mark colour, amber only on the border, no text under 14 px). Regenerate after changing them:

```powershell
npm install --no-save playwright-core   # uses the Edge or Chrome already installed; not a site dependency
npm run social
```

## SEO and GEO plumbing

- **Head tags:** Starlight emits title, description, canonical and Open Graph basics; `src/route-data.ts`
  adds per-language `og:image`, `og:locale`, hreflang with `x-default`, robots for fallbacks, and JSON-LD
  (`SoftwareApplication` + `SoftwareSourceCode` + `WebSite` on the landing pages, `BreadcrumbList` on docs pages,
  `FAQPage` on pages with `faq: true`). No ratings, no version or download URL until a release exists.
- **Sitemap:** `sitemap-index.xml`, with hreflang alternates and `lastmod` from git.
- **llms.txt:** `starlight-llms-txt` generates `llms.txt`, `llms-full.txt`, `llms-small.txt` and one file per
  documentation group; the page index inside `llms.txt` is built from the English pages' titles and descriptions.
- **robots.txt:** generated by `src/pages/robots.txt.ts`; it welcomes search and AI crawlers and names the
  sitemap. Crawlers read robots.txt only at the root of a host. On the project address
  (`https://<owner>.github.io/<repo>/`) the file is published at `/<repo>/robots.txt`, where it has no effect
  (nothing is blocked either). It works as intended on a custom domain; alternatively copy it into the owner's
  `<owner>.github.io` repository.
- **Search Console / Bing:** on the project address use a URL-prefix property verified with an HTML tag
  (add it to `head` in `astro.config.mjs`). Submit `sitemap-index.xml`.
- **Last updated:** from git history in CI (the workflow checks out the full history). Files that are not
  committed yet show their modification time.
- **Nothing third-party:** no analytics, trackers, external fonts or scripts. Search is Pagefind, built into
  the static site.

## Deploy

`.github/workflows/docs.yml` builds on every push to `main` that touches `website/`, `assets/brand/` or the
workflow, and deploys with GitHub's Pages actions. The build step is `npm run build:ci`: a clean build without the
content cache, then the SEO check and the link and anchor check. If either check fails, nothing is deployed. One-time setup: repository Settings -> Pages -> Source:
"GitHub Actions". Pull requests build and run the checks without deploying.
