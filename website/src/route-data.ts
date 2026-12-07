/**
 * Starlight route middleware: runs for every page and finishes the <head>.
 *
 *  - hreflang lists only the languages that really have this page (+ x-default).
 *  - An untranslated fallback page (English text served under /<locale>/…) gets
 *    <meta name="robots" content="noindex, follow">, keeps its own canonical and has no hreflang.
 *  - Open Graph / Twitter image and locale tags.
 *  - JSON-LD: BreadcrumbList on docs pages, FAQPage on `faq: true` pages,
 *    SoftwareApplication + SoftwareSourceCode + WebSite on the landing page.
 *  - "Last updated" falls back to the file's modification time while a page is not committed yet.
 */
import fs from 'node:fs';
import { defineRouteMiddleware } from '@astrojs/starlight/route-data';
import { getCollection } from 'astro:content';
import { ogImages } from 'virtual:gwu/content-map';
import { identity, locales, localeKeys, groups, links, abs, localePath, siteUrl } from '../site.config.mjs';
import { splitPath } from './lib/content-map.mjs';
import { extractFaq } from './lib/faq';
import { getLanding } from './i18n/landing';

type HeadEntry = { tag: string; attrs?: Record<string, string | boolean | undefined>; content?: string };

const basePrefix = identity.base.replace(/\/+$/, '');
const localeTable = locales as Record<string, { label: string; lang: string; og: string }>;
const MIT_URL = 'https://spdx.org/licenses/MIT.html';

/** JSON-LD must not be able to close its own <script> element. */
const jsonLd = (data: unknown): HeadEntry => ({
	tag: 'script',
	attrs: { type: 'application/ld+json' },
	content: JSON.stringify(data).replace(/</g, '\\u003c'),
});

const pageUrl = (localeKey: string, slug: string) => identity.origin + localePath(localeKey, slug ? slug + '/' : '');

/**
 * slug -> locale keys that really have this page, read from the same content collection Starlight
 * renders from (so head tags can never disagree with the pages that exist). Built once per run.
 */
let translatedPromise: Promise<Record<string, string[]>> | undefined;
function getTranslated(): Promise<Record<string, string[]>> {
	translatedPromise ??= getCollection('docs').then((docs) => {
		const map: Record<string, string[]> = {};
		for (const doc of docs) {
			if (import.meta.env.PROD && doc.data.draft) continue;
			const { locale, slug } = splitPath(doc.id === 'index' ? '' : doc.id.replace(/\/index$/, ''), localeKeys);
			(map[slug] ??= []).push(locale);
		}
		return map;
	});
	return translatedPromise;
}

export const onRequest = defineRouteMiddleware(async (context) => {
	const translated = await getTranslated();
	const route = context.locals.starlightRoute;
	const { entry } = route;
	const head = route.head as HeadEntry[];

	let pathname = context.url.pathname;
	if (basePrefix && pathname.startsWith(basePrefix)) pathname = pathname.slice(basePrefix.length);
	const { locale: localeKey, slug } = splitPath(pathname, localeKeys);
	const lang = localeTable[localeKey]?.lang ?? 'en';
	const is404 = entry.id === '404' || entry.id.endsWith('/404') || slug === '404' || slug === '404.html';
	const isLanding = entry.data.landing === true;
	const isFallback = route.isFallback === true;

	// ---- last updated: git date, else the file's mtime (uncommitted pages, local previews) ----
	if (!route.lastUpdated && entry.data.lastUpdated !== false && entry.filePath && !is404) {
		try {
			route.lastUpdated = fs.statSync(entry.filePath).mtime;
		} catch {
			/* keep undefined */
		}
	}

	// ---- hreflang: rebuild from the real translations ----
	for (let i = head.length - 1; i >= 0; i--) {
		const h = head[i];
		if (h.tag === 'link' && h.attrs?.rel === 'alternate' && h.attrs?.hreflang) head.splice(i, 1);
	}
	const real = Object.keys(localeTable).filter((key) => (translated[slug] ?? []).includes(key));
	if (!is404 && !isFallback && real.includes(localeKey)) {
		for (const key of real) {
			head.push({ tag: 'link', attrs: { rel: 'alternate', hreflang: localeTable[key].lang, href: pageUrl(key, slug) } });
		}
		head.push({
			tag: 'link',
			attrs: { rel: 'alternate', hreflang: 'x-default', href: pageUrl(real.includes('root') ? 'root' : real[0], slug) },
		});
	}

	// ---- robots ----
	if (isFallback || is404) {
		head.push({ tag: 'meta', attrs: { name: 'robots', content: 'noindex, follow' } });
	}

	// ---- Open Graph / Twitter ----
	const ogLocale = head.find((h) => h.tag === 'meta' && h.attrs?.property === 'og:locale');
	if (ogLocale?.attrs) ogLocale.attrs.content = localeTable[isFallback ? 'root' : localeKey]?.og ?? 'en_US';
	if (!isFallback) {
		for (const key of real) {
			if (key !== localeKey) head.push({ tag: 'meta', attrs: { property: 'og:locale:alternate', content: localeTable[key].og } });
		}
	}
	const landing = getLanding(localeKey);
	const ogKey = localeKey === 'root' ? 'en' : localeKey;
	const ogFile = ogImages.includes(`${ogKey}.png`) ? `${ogKey}.png` : 'en.png';
	const ogAlt = ogFile === 'en.png' ? getLanding('root').meta.ogAlt : landing.meta.ogAlt;
	head.push(
		{ tag: 'meta', attrs: { property: 'og:image', content: abs(`og/${ogFile}`) } },
		{ tag: 'meta', attrs: { property: 'og:image:type', content: 'image/png' } },
		{ tag: 'meta', attrs: { property: 'og:image:width', content: '1200' } },
		{ tag: 'meta', attrs: { property: 'og:image:height', content: '630' } },
		{ tag: 'meta', attrs: { property: 'og:image:alt', content: ogAlt } },
		{ tag: 'meta', attrs: { name: 'twitter:image', content: abs(`og/${ogFile}`) } },
		{ tag: 'meta', attrs: { name: 'twitter:image:alt', content: ogAlt } },
	);

	if (is404) {
		// The 404 page is served for any unknown URL: it has no address of its own to declare.
		for (let i = head.length - 1; i >= 0; i--) {
			const h = head[i];
			if ((h.tag === 'link' && h.attrs?.rel === 'canonical') || (h.tag === 'meta' && h.attrs?.property === 'og:url')) head.splice(i, 1);
		}
		return;
	}

	// ---- landing page: own <title>, og:type, software JSON-LD ----
	if (isLanding) {
		const m = isFallback ? getLanding('root').meta : landing.meta;
		const title = head.find((h) => h.tag === 'title');
		if (title) title.content = m.title;
		for (const h of head) {
			if (h.tag !== 'meta' || !h.attrs) continue;
			if (h.attrs.property === 'og:title') h.attrs.content = m.title;
			if (h.attrs.property === 'og:type') h.attrs.content = 'website';
			if (h.attrs.property === 'og:description' || h.attrs.name === 'description') h.attrs.content = m.description;
		}
		const url = pageUrl(localeKey, '');
		head.push(
			jsonLd({
				'@context': 'https://schema.org',
				'@graph': [
					{
						'@type': 'WebSite',
						'@id': `${siteUrl}#website`,
						name: identity.name,
						url: siteUrl,
						inLanguage: Object.values(localeTable).map((l) => l.lang),
					},
					{
						'@type': 'SoftwareApplication',
						'@id': `${siteUrl}#software`,
						name: identity.name,
						description: m.description,
						url,
						applicationCategory: 'DeveloperApplication',
						applicationSubCategory: 'Model Context Protocol (MCP) server',
						operatingSystem: 'Windows 11',
						isAccessibleForFree: true,
						offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
						license: MIT_URL,
						image: abs(`og/${ogFile}`),
						inLanguage: lang,
						sameAs: [links.repo],
						softwareHelp: { '@type': 'CreativeWork', url: pageUrl((translated['start'] ?? []).includes(localeKey) ? localeKey : 'root', 'start') },
					},
					{
						'@type': 'SoftwareSourceCode',
						'@id': `${siteUrl}#source`,
						name: `${identity.name} source code`,
						description: m.description,
						codeRepository: links.repo,
						programmingLanguage: 'Rust',
						runtimePlatform: 'Windows 11',
						license: MIT_URL,
						targetProduct: { '@id': `${siteUrl}#software` },
					},
				],
			}),
		);
		return;
	}

	// ---- docs pages: breadcrumbs ----
	const crumbLocale = isFallback ? 'root' : localeKey;
	const crumbLang = localeTable[crumbLocale].lang;
	const crumbs: { name: string; item: string }[] = [{ name: identity.name, item: pageUrl(localeKey, '') }];
	const group = groups.find((g) => slug === g.dir || slug.startsWith(g.dir + '/'));
	if (group) {
		const label = (group.label as Record<string, string>)[crumbLang] ?? group.label.en;
		crumbs.push({ name: label, item: pageUrl(localeKey, group.dir) });
	}
	if (!group || slug !== group.dir) crumbs.push({ name: entry.data.title, item: pageUrl(localeKey, slug) });
	head.push(
		jsonLd({
			'@context': 'https://schema.org',
			'@type': 'BreadcrumbList',
			itemListElement: crumbs.map((c, i) => ({ '@type': 'ListItem', position: i + 1, name: c.name, item: c.item })),
		}),
	);

	// ---- FAQ pages ----
	if (entry.data.faq && typeof entry.body === 'string') {
		const qa = extractFaq(entry.body);
		if (qa.length) {
			head.push(
				jsonLd({
					'@context': 'https://schema.org',
					'@type': 'FAQPage',
					inLanguage: crumbLang,
					mainEntity: qa.map(({ question, answer }) => ({
						'@type': 'Question',
						name: question,
						acceptedAnswer: { '@type': 'Answer', text: answer },
					})),
				}),
			);
		}
	}
});
