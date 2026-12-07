// @ts-check
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import sitemap from '@astrojs/sitemap';
import starlightLlmsTxt from 'starlight-llms-txt';
import { identity, locales, localeKeys, groups, links, abs, localePath, siteUrl } from './site.config.mjs';
import { scanDocs, splitPath, gitDates } from './src/lib/content-map.mjs';
import { relativeMarkdownLinks } from './src/lib/md-links.mjs';
import { stripHtmlComments } from './src/lib/strip-comments.mjs';
import { imageCaptions } from './src/lib/captions.mjs';
import { themedImages } from './src/lib/themed-images.mjs';

const root = path.dirname(fileURLToPath(import.meta.url));
const docsDir = path.join(root, 'src/content/docs');

// Which language really has which page (see src/lib/content-map.mjs).
const pages = scanDocs(docsDir, localeKeys);
const dates = gitDates(docsDir);
const ogImages = fs.existsSync(path.join(root, 'public/og'))
	? fs.readdirSync(path.join(root, 'public/og')).filter((f) => f.endsWith('.png'))
	: [];

const basePrefix = identity.base.replace(/\/+$/, '');
/** Map an absolute page URL from the build to { locale, slug }. */
const parseUrl = (url) => {
	let pathname = new URL(url).pathname;
	if (basePrefix && pathname.startsWith(basePrefix)) pathname = pathname.slice(basePrefix.length);
	return splitPath(pathname, localeKeys);
};

/**
 * Robots and hreflang tags of a built page, read from dist/. The route middleware (src/route-data.ts)
 * decides them once; the sitemap repeats that decision instead of making its own.
 * @returns {{ noindex: boolean, alternates: { lang: string, url: string }[] } | null}
 */
const headCache = new Map();
/** The build output folder; `astro build --outDir <dir>` changes it (set in the gwu-markdown integration). */
let outDir = path.join(root, 'dist');
function builtHead(url) {
	if (headCache.has(url)) return headCache.get(url);
	let pathname = decodeURIComponent(new URL(url).pathname);
	if (basePrefix && pathname.startsWith(basePrefix)) pathname = pathname.slice(basePrefix.length);
	const file = path.join(outDir, pathname, pathname.endsWith('/') ? 'index.html' : '');
	let result = null;
	if (fs.existsSync(file) && fs.statSync(file).isFile()) {
		const html = fs.readFileSync(file, 'utf8');
		const head = html.slice(0, html.indexOf('</head>'));
		const attr = (tag, name) => (new RegExp(`\\s${name}="([^"]*)"`).exec(tag)?.[1] ?? '').replace(/&amp;/g, '&');
		const tags = [...head.matchAll(/<(?:link|meta)\b[^>]*>/g)].map((m) => m[0]);
		result = {
			noindex: tags.some((t) => attr(t, 'name') === 'robots' && /noindex/.test(attr(t, 'content'))),
			alternates: tags
				.filter((t) => attr(t, 'rel') === 'alternate' && attr(t, 'hreflang'))
				.map((t) => ({ lang: attr(t, 'hreflang'), url: attr(t, 'href') })),
		};
	}
	headCache.set(url, result);
	return result;
}

// One-sentence description of the project, used for the site description and llms.txt.
const description =
	`${identity.name} is an open-source MCP server that lets AI clients such as Claude Code, Cursor, Codex and the Gemini app ` +
	'see and operate a Windows PC: screen, mouse and keyboard, shell, files, Office documents and Chrome.';

/** A page index for llms.txt: every English docs page, grouped like the sidebar. */
function llmsPageIndex() {
	const blocks = [];
	for (const group of groups) {
		const items = Object.entries(pages)
			.filter(([slug, p]) => (slug === group.dir || slug.startsWith(group.dir + '/')) && p.locales.includes('root'))
			.sort(([a], [b]) => a.localeCompare(b, 'en'))
			.map(([slug, p]) => `- [${p.title || slug}](${abs(slug + '/')})${p.description ? `: ${p.description}` : ''}`);
		if (items.length) blocks.push(`**${group.label.en}**\n\n${items.join('\n')}`);
	}
	return blocks.join('\n\n');
}

export default defineConfig({
	site: identity.origin,
	base: identity.base || undefined,
	trailingSlash: 'always',
	// A second build can run next to another one (reviews, CI experiments) without sharing its cache:
	// set GWU_CACHE_DIR and pass `--outDir <dir>` to `astro build`. Unset = Astro's default cache folder.
	...(process.env.GWU_CACHE_DIR ? { cacheDir: process.env.GWU_CACHE_DIR } : {}),
	build: { format: 'directory' },
	integrations: [
		starlight({
			title: identity.name,
			// Command lines (PowerShell, Command Prompt, shells) wrap inside their box, with wrapped lines
			// indented, so the end of a long command is visible on every screen; the copy button still
			// copies the original single line. Configuration blocks (JSON, YAML, TOML) and plain text
			// keep their line structure and scroll sideways (with an edge hint, see src/styles/docs.css).
			expressiveCode: {
				defaultProps: {
					overridesByLang: {
						'powershell,ps1,ps,cmd,bat,batch,sh,bash,shell,console': { wrap: true, hangingIndent: 4 },
					},
				},
			},
			description,
			logo: {
				light: '../assets/brand/logo-wordmark-light.svg',
				dark: '../assets/brand/logo-wordmark-dark.svg',
				alt: identity.name,
				replacesTitle: true,
			},
			favicon: '/favicon.svg',
			defaultLocale: 'root',
			locales: Object.fromEntries(
				Object.entries(locales).map(([key, { label, lang }]) => [key, { label, lang }]),
			),
			social: [{ icon: 'github', label: 'GitHub', href: links.repo }],
			editLink: { baseUrl: links.editBase },
			lastUpdated: true,
			pagination: true,
			credits: false,
			// src/pages/404.astro replaces Starlight's built-in 404 route.
			disable404Route: true,
			tableOfContents: { minHeadingLevel: 2, maxHeadingLevel: 3 },
			sidebar: groups.map((group) => ({
				label: group.label.en,
				translations: Object.fromEntries(Object.entries(group.label).filter(([lang]) => lang !== 'en')),
				items: [{ autogenerate: { directory: group.dir } }],
			})),
			customCss: ['./src/styles/brand.css', './src/styles/theme.css', './src/styles/docs.css'],
			routeMiddleware: './src/route-data.ts',
			components: {
				Footer: './src/components/overrides/Footer.astro',
				PageTitle: './src/components/overrides/PageTitle.astro',
			},
			head: [
				{ tag: 'link', attrs: { rel: 'icon', href: `${basePrefix}/favicon.ico`, sizes: '32x32' } },
				{ tag: 'link', attrs: { rel: 'apple-touch-icon', href: `${basePrefix}/apple-touch-icon.png` } },
				{ tag: 'meta', attrs: { name: 'theme-color', content: '#090d16', media: '(prefers-color-scheme: dark)' } },
				{ tag: 'meta', attrs: { name: 'theme-color', content: '#f8fafc', media: '(prefers-color-scheme: light)' } },
			],
			plugins: [
				starlightLlmsTxt({
					projectName: identity.name,
					description,
					details: [
						`- Source code and releases: ${links.repo} (${identity.license} licence).`,
						`- ${identity.name} is an independent open-source project. It is not affiliated with, endorsed by or sponsored by Google.`,
						'- This file and the linked documentation sets contain the English pages only. Simplified Chinese and Japanese translations of most pages are published at the same paths under `/zh-cn/` and `/ja/`.',
						'',
						'Pages:',
						'',
						llmsPageIndex(),
					].join('\n'),
					customSets: groups.map((group) => ({
						label: group.label.en,
						paths: [`${group.dir}`, `${group.dir}/**`],
						description: `the "${group.label.en}" section of the ${identity.name} documentation`,
					})),
					// The landing page is marketing layout, not documentation: keep it out of the abridged file.
					exclude: ['index'],
					promote: ['index*', 'start', 'start/**'],
				}),
			],
		}),
		{
			// Relative links to .md files (the form that also works on GitHub) become page URLs;
			// HTML comments (editorial notes) are removed.
			name: 'gwu-markdown',
			hooks: {
				'astro:config:done'({ config, logger }) {
					outDir = fileURLToPath(config.outDir);
					if (path.resolve(outDir) !== path.join(root, 'dist')) logger.info(`build output folder: ${outDir}`);
				},
				'astro:config:setup'({ config, logger }) {
					const processor = /** @type {any} */ (config.markdown?.processor);
					if (Array.isArray(processor?.options?.hastPlugins)) {
						processor.options.hastPlugins.push(relativeMarkdownLinks({ docsDir, base: identity.base, localeKeys }));
						// Editorial notes written as HTML comments stay out of the published HTML.
						processor.options.hastPlugins.push(stripHtmlComments({ docsDir }));
						// An italic paragraph right under an image becomes a styled caption.
						// name-dark.png next to name.png: both are rendered, the theme picks one.
						processor.options.hastPlugins.push(themedImages({ docsDir }));
						processor.options.hastPlugins.push(imageCaptions({ docsDir }));
					} else {
						logger.warn('Markdown processor has no hastPlugins list: relative .md links will not be rewritten.');
					}
				},
			},
		},
		// Registered explicitly (Starlight would add a default one) so untranslated fallback pages
		// stay out of the sitemap and out of its hreflang alternates.
		sitemap({
			i18n: {
				defaultLocale: 'root',
				locales: Object.fromEntries(Object.entries(locales).map(([key, { lang }]) => [key, lang])),
			},
			// Both hooks run after the pages are written, so they read the built HTML: a page that says
			// "noindex" is left out, and the alternates are exactly the page's own hreflang links.
			filter(page) {
				const { slug } = parseUrl(page);
				if (slug === '404') return false;
				const head = builtHead(page);
				return !head || !head.noindex;
			},
			serialize(item) {
				const head = builtHead(item.url);
				if (head) item.links = head.alternates.length > 2 ? head.alternates : undefined;
				const { locale, slug } = parseUrl(item.url);
				const committed = dates[pages[slug]?.files[locale] ?? ''];
				if (committed) item.lastmod = new Date(committed).toISOString();
				return item;
			},
		}),
	],
	// (Markdown link rewriting is registered by the `gwu-markdown` integration above.)
	vite: {
		// Brand tokens and logos are imported straight from ../assets/brand (one source of truth).
		server: { fs: { allow: ['..'] } },
		plugins: [
			{
				name: 'gwu-content-map',
				resolveId(id) {
					if (id === 'virtual:gwu/content-map') return '\0virtual:gwu/content-map';
				},
				load(id) {
					if (id !== '\0virtual:gwu/content-map') return;
					return `export const ogImages = ${JSON.stringify(ogImages)};\nexport const siteUrl = ${JSON.stringify(siteUrl)};`;
				},
			},
		],
	},
});
