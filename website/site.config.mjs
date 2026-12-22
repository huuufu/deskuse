// @ts-check
/**
 * Site identity: THE one place that says who and where this site is.
 *
 * Canonical URLs, hreflang, the sitemap, Open Graph URLs, JSON-LD, edit links, GitHub links,
 * robots.txt and llms.txt are all derived from the values below. Nothing else in `website/`
 * may hard-code the origin, the base path, the repository or the product name.
 *
 * Moving to a custom domain or another owner = edit `identity` (see website/README.md).
 */

export const identity = {
	/** Product name as shown to people. */
	name: 'DeskUse',
	/** Name of the executable and of the MCP server entry used in client configs. */
	binary: 'deskuse',
	/** Scheme + host, no trailing slash. Custom domain: 'https://www.example.com'. */
	origin: 'https://huuufu.github.io',
	/** Path the site is served under, with a leading slash and no trailing slash. Custom domain: ''. */
	base: '/deskuse',
	/** GitHub "owner/name". */
	repo: 'huuufu/deskuse',
	/** Branch that edit links point to. */
	branch: 'main',
	/** Folder of this site inside the repository. */
	siteDir: 'website',
	/** SPDX licence id of the project. */
	license: 'MIT',
};

/**
 * Languages. English lives at the site root; every other key is both the URL prefix and the
 * folder name under src/content/docs/. Adding a language = one line here + that folder
 * (and optionally src/i18n/landing/<key>.ts; without it the landing page falls back to English).
 *
 * `lang` is the BCP-47 tag used for <html lang>, hreflang and built-in UI strings.
 * `og` is the Open Graph locale.
 */
export const locales = {
	root: { label: 'English', lang: 'en', og: 'en_US' },
	'zh-cn': { label: '简体中文', lang: 'zh-CN', og: 'zh_CN' },
	ja: { label: '日本語', lang: 'ja', og: 'ja_JP' },
};

/**
 * Documentation groups = top-level folders in src/content/docs/ = sidebar sections, in this order.
 * Labels are keyed by `lang` (see `locales`); a missing language falls back to `en`.
 */
export const groups = [
	// A group label must not repeat the sidebar label of a page inside the group
	// (zh-CN: the quickstart page is 「快速开始」, so the group is 「入门」).
	{ dir: 'start', label: { en: 'Getting started', 'zh-CN': '入门', ja: 'はじめに' } },
	{ dir: 'clients', label: { en: 'Connect your AI client', 'zh-CN': '连接 AI 客户端', ja: 'AI クライアントを接続' } },
	{ dir: 'guides', label: { en: 'How-to guides', 'zh-CN': '操作指南', ja: 'ハウツーガイド' } },
	{ dir: 'concepts', label: { en: 'Concepts', 'zh-CN': '核心概念', ja: 'しくみと安全性' } },
	{ dir: 'reference', label: { en: 'Reference', 'zh-CN': '参考文档', ja: 'リファレンス' } },
	{ dir: 'compare', label: { en: 'Comparisons', 'zh-CN': '对比与替代方案', ja: '比較と代替' } },
	{ dir: 'help', label: { en: 'Help', 'zh-CN': '帮助', ja: 'ヘルプ' } },
];

/**
 * Demo media on the landing page. `null` shows the built-in schematic illustration.
 * `src` is the path of a picture or clip inside website/public/, e.g. 'media/demo.mp4'. An .mp4
 * or .webm is a <video> that plays without sound and starts again at its end, and stands still
 * for people who have asked for less motion; anything else is an <img>. `poster` is the still
 * picture of a video; `width` and `height` are its size in pixels. A language can have files of
 * its own in `translated`.
 *
 * The clips are drawn, not recorded: ../assets/readme/src/live-demo/render.mjs makes them.
 */
export const demoMedia = {
	/** @type {string | null} */
	src: 'media/demo.mp4',
	/** @type {string | null} */
	poster: 'media/demo-poster.webp',
	width: 1664,
	height: 1040,
	/** @type {Record<string, { src: string, poster: string }>} */
	translated: {
		'zh-cn': { src: 'media/demo-zh-CN.mp4', poster: 'media/demo-poster-zh-CN.webp' },
		ja: { src: 'media/demo-ja.mp4', poster: 'media/demo-poster-ja.webp' },
	},
};

// ---------------------------------------------------------------------------------------------
// Derived values. Do not edit below when moving the site; edit `identity` above.
// ---------------------------------------------------------------------------------------------

const base = identity.base.replace(/\/+$/, '');

/** Absolute URL of the site root, with a trailing slash. */
export const siteUrl = `${identity.origin}${base}/`;

/** Root-relative path inside the site (includes the base). `path('start/')` -> '/deskuse/start/'. */
export function path(p = '') {
	return `${base}/${String(p).replace(/^\/+/, '')}`;
}

/** Absolute URL inside the site. `abs('start/')` -> 'https://…/deskuse/start/'. */
export function abs(p = '') {
	return `${identity.origin}${path(p)}`;
}

/** Locale keys other than the root one, e.g. ['zh-cn', 'ja']. */
export const localeKeys = Object.keys(locales).filter((k) => k !== 'root');

/** Root-relative path of a page for a locale key ('root' | 'zh-cn' | …). */
export function localePath(localeKey, p = '') {
	const prefix = !localeKey || localeKey === 'root' ? '' : `${localeKey}/`;
	return path(prefix + String(p).replace(/^\/+/, ''));
}

/** `lang` (BCP-47) for a locale key, and back. */
export function langOf(localeKey) {
	return (locales[localeKey || 'root'] ?? locales.root).lang;
}

const github = `https://github.com/${identity.repo}`;

export const links = {
	repo: github,
	releases: `${github}/releases`,
	issues: `${github}/issues`,
	discussions: `${github}/discussions`,
	security: `${github}/security`,
	/** Base for "Edit this page" links; Starlight appends the path of the source file. */
	editBase: `${github}/edit/${identity.branch}/${identity.siteDir}/`,
	sitemap: abs('sitemap-index.xml'),
	llms: abs('llms.txt'),
	llmsFull: abs('llms-full.txt'),
};

export default { identity, locales, groups, demoMedia, siteUrl, path, abs, localePath, langOf, localeKeys, links };
