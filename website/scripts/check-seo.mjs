// Checks the SEO plumbing of the built site (dist/): canonical, hreflang reciprocity, noindex on
// untranslated fallback pages, sitemap contents, JSON-LD validity, social images, robots/llms files.
//   node scripts/check-seo.mjs        exit code 1 when a check fails
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { identity, locales, localeKeys, abs } from '../site.config.mjs';
import { scanDocs, splitPath } from '../src/lib/content-map.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
// --dist <dir>: check another build output folder (default: website/dist).
const distArg = process.argv.indexOf('--dist');
const dist = distArg > -1 ? path.resolve(process.argv[distArg + 1]) : path.join(root, 'dist');
const base = identity.base.replace(/\/+$/, '');
if (!fs.existsSync(dist)) {
	console.error(`${dist} not found. Run "npm run build" first.`);
	process.exit(2);
}

const errors = [];
const fail = (page, message) => errors.push(`${page}: ${message}`);
const decode = (s) => s.replace(/&amp;/g, '&').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>');
const attr = (tag, name) => {
	const m = new RegExp(`\\s${name}="([^"]*)"`).exec(tag);
	return m ? decode(m[1]) : undefined;
};

const translated = scanDocs(path.join(root, 'src/content/docs'), localeKeys);
const langToKey = Object.fromEntries(Object.entries(locales).map(([key, value]) => [value.lang, key]));

/** @type {Map<string, any>} url -> page info */
const pages = new Map();
(function walk(dir) {
	for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
		const full = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			if (!['pagefind', '_astro'].includes(entry.name)) walk(full);
			continue;
		}
		if (entry.name !== 'index.html') continue;
		const rel = path.relative(dist, full).split(path.sep).join('/').replace(/index\.html$/, '');
		const html = fs.readFileSync(full, 'utf8');
		const head = html.slice(0, html.indexOf('</head>'));
		const url = abs(rel);
		const links = [...head.matchAll(/<link\b[^>]*>/g)].map((m) => m[0]);
		const metas = [...head.matchAll(/<meta\b[^>]*>/g)].map((m) => m[0]);
		const info = {
			rel: rel || '(home)',
			url,
			lang: attr(/<html\b[^>]*>/.exec(html)?.[0] ?? '', 'lang'),
			title: decode(/<title>([^<]*)<\/title>/.exec(head)?.[1] ?? ''),
			description: metas.map((t) => (attr(t, 'name') === 'description' ? attr(t, 'content') : undefined)).find(Boolean),
			canonicals: links.filter((t) => attr(t, 'rel') === 'canonical').map((t) => attr(t, 'href')),
			alternates: links
				.filter((t) => attr(t, 'rel') === 'alternate' && attr(t, 'hreflang'))
				.map((t) => ({ lang: attr(t, 'hreflang'), href: attr(t, 'href') })),
			robots: metas.map((t) => (attr(t, 'name') === 'robots' ? attr(t, 'content') : undefined)).find(Boolean) ?? '',
			ogImage: metas.map((t) => (attr(t, 'property') === 'og:image' ? attr(t, 'content') : undefined)).find(Boolean),
			jsonld: [...head.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)].map((m) => m[1]),
			...splitPath(rel, localeKeys),
		};
		pages.set(url, info);
	}
})(dist);

const sitemapUrls = new Set();
const sitemapAlternates = new Map();
for (const file of fs.readdirSync(dist).filter((f) => /^sitemap-\d+\.xml$/.test(f))) {
	const xml = fs.readFileSync(path.join(dist, file), 'utf8');
	for (const block of xml.matchAll(/<url>([\s\S]*?)<\/url>/g)) {
		const loc = decode(/<loc>([^<]*)<\/loc>/.exec(block[1])?.[1] ?? '');
		sitemapUrls.add(loc);
		sitemapAlternates.set(
			loc,
			[...block[1].matchAll(/<xhtml:link\b[^>]*>/g)].map((m) => ({ lang: attr(m[0], 'hreflang'), href: attr(m[0], 'href') })),
		);
	}
}

const types = (data) => {
	const out = [];
	const visit = (node) => {
		if (Array.isArray(node)) return node.forEach(visit);
		if (node && typeof node === 'object') {
			if (node['@type']) out.push(...[].concat(node['@type']));
			if (node['@graph']) visit(node['@graph']);
		}
	};
	visit(data);
	return out;
};

let indexable = 0;
let fallbacks = 0;
let jsonldBlocks = 0;
for (const page of pages.values()) {
	const { rel } = page;
	if (page.slug === '404') {
		if (!/noindex/.test(page.robots)) fail(rel, '404 page is not noindex');
		if (sitemapUrls.has(page.url)) fail(rel, '404 page is listed in the sitemap');
		continue;
	}
	const known = translated[page.slug];
	const isFallback = !!known && !known.locales.includes(page.locale);
	const noindex = /noindex/.test(page.robots);
	const expectedLang = locales[page.locale]?.lang;

	if (!page.title) fail(rel, 'empty <title>');
	if (!page.description) fail(rel, 'no meta description');
	if (page.canonicals.length !== 1) fail(rel, `expected one canonical, found ${page.canonicals.length}`);
	else if (page.canonicals[0] !== page.url) fail(rel, `canonical is ${page.canonicals[0]}, expected ${page.url}`);
	if (!page.ogImage) fail(rel, 'no og:image');
	else {
		const p = new URL(page.ogImage).pathname.slice(base.length);
		if (!fs.existsSync(path.join(dist, p))) fail(rel, `og:image file missing: ${p}`);
	}

	for (const raw of page.jsonld) {
		jsonldBlocks++;
		try {
			const data = JSON.parse(raw);
			if (data['@context'] !== 'https://schema.org') fail(rel, 'JSON-LD without schema.org @context');
			page.types = [...(page.types ?? []), ...types(data)];
		} catch (e) {
			fail(rel, `JSON-LD does not parse: ${e.message}`);
		}
	}
	const has = (type) => (page.types ?? []).includes(type);
	if (page.slug === '') {
		for (const type of ['SoftwareApplication', 'SoftwareSourceCode', 'WebSite']) if (!has(type)) fail(rel, `landing page lacks ${type} JSON-LD`);
		if (has('AggregateRating') || has('Review')) fail(rel, 'ratings must not be present');
	} else if (!has('BreadcrumbList')) fail(rel, 'docs page lacks BreadcrumbList JSON-LD');

	if (isFallback) {
		fallbacks++;
		if (!noindex) fail(rel, 'untranslated fallback page is not noindex');
		if (page.alternates.length) fail(rel, 'fallback page must not carry hreflang');
		if (sitemapUrls.has(page.url)) fail(rel, 'fallback page is listed in the sitemap');
		if (page.lang !== expectedLang) fail(rel, `<html lang> is ${page.lang}, expected ${expectedLang}`);
		continue;
	}

	indexable++;
	if (noindex) fail(rel, 'translated page is noindex');
	if (page.lang !== expectedLang) fail(rel, `<html lang> is ${page.lang}, expected ${expectedLang}`);
	if (!sitemapUrls.has(page.url)) fail(rel, 'not in the sitemap');
	const self = page.alternates.find((a) => a.href === page.url);
	if (!self) fail(rel, 'hreflang set does not list the page itself');
	else if (self.lang !== expectedLang) fail(rel, `self hreflang is ${self.lang}, expected ${expectedLang}`);
	if (!page.alternates.some((a) => a.lang === 'x-default')) fail(rel, 'no x-default hreflang');
	const expected = (known?.locales ?? [page.locale]).map((key) => locales[key]?.lang).sort();
	const found = page.alternates.filter((a) => a.lang !== 'x-default').map((a) => a.lang).sort();
	if (JSON.stringify(expected) !== JSON.stringify(found)) fail(rel, `hreflang languages ${found} differ from real translations ${expected}`);
	for (const alt of page.alternates) {
		if (alt.lang === 'x-default') continue;
		const other = pages.get(alt.href);
		if (!other) {
			fail(rel, `hreflang ${alt.lang} points at a missing page ${alt.href}`);
			continue;
		}
		if (/noindex/.test(other.robots)) fail(rel, `hreflang ${alt.lang} points at a noindex page`);
		if (!other.alternates.some((b) => b.href === page.url)) fail(rel, `hreflang ${alt.lang} is not reciprocal (${other.rel} does not link back)`);
		if (langToKey[alt.lang] !== other.locale) fail(rel, `hreflang ${alt.lang} points at a ${other.locale} URL`);
	}
	const sm = (sitemapAlternates.get(page.url) ?? []).map((a) => `${a.lang} ${a.href}`).sort();
	const hd = page.alternates.map((a) => `${a.lang} ${a.href}`).sort();
	if (page.alternates.length > 2 && JSON.stringify(sm) !== JSON.stringify(hd)) fail(rel, 'sitemap alternates differ from the page hreflang set');
}

for (const url of sitemapUrls) if (!pages.has(url)) errors.push(`sitemap lists a URL with no page: ${url}`);

const faqPages = [...pages.values()].filter((p) => (p.types ?? []).includes('FAQPage'));
for (const file of ['robots.txt', 'llms.txt', 'llms-full.txt', 'llms-small.txt', 'sitemap-index.xml', '404.html', 'favicon.svg']) {
	if (!fs.existsSync(path.join(dist, file))) errors.push(`missing file: ${file}`);
}
const robots = fs.existsSync(path.join(dist, 'robots.txt')) ? fs.readFileSync(path.join(dist, 'robots.txt'), 'utf8') : '';
if (!robots.includes(`Sitemap: ${abs('sitemap-index.xml')}`)) errors.push('robots.txt has no absolute Sitemap line');
if (/^Disallow:\s*\S/m.test(robots)) errors.push('robots.txt disallows something');

console.log(
	[
		`Pages: ${pages.size}  indexable: ${indexable}  untranslated fallbacks (noindex): ${fallbacks}`,
		`Sitemap URLs: ${sitemapUrls.size}`,
		`JSON-LD blocks parsed: ${jsonldBlocks}  FAQPage on: ${faqPages.map((p) => p.rel).join(', ') || 'none'}`,
	].join('\n'),
);
if (errors.length) {
	console.log(`\nFailed checks: ${errors.length}`);
	for (const e of errors) console.log('  ' + e);
	process.exit(1);
}
console.log('All SEO checks passed.');
