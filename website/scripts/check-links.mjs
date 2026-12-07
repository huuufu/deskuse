// Checks every internal link, anchor and asset reference in the built site (dist/), on English,
// translated and fallback pages alike, and that every translated page carries the heading anchors
// of its English page. No network access: external URLs are counted, not fetched.
//   node scripts/check-links.mjs            exit code 1 when something is broken
//   node scripts/check-links.mjs --json     machine-readable result
//   node scripts/check-links.mjs --warn     report, but always exit 0 (CI warning mode)
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { identity, localeKeys } from '../site.config.mjs';
import { scanDocs } from '../src/lib/content-map.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
// --dist <dir>: check another build output folder (default: website/dist).
const distArg = process.argv.indexOf('--dist');
const dist = distArg > -1 ? path.resolve(process.argv[distArg + 1]) : path.join(root, 'dist');
const base = identity.base.replace(/\/+$/, '');
const asJson = process.argv.includes('--json');
// --warn: report broken links as GitHub Actions warnings and exit 0 (used by `npm run build:ci`).
const warnOnly = process.argv.includes('--warn');

if (!fs.existsSync(dist)) {
	console.error(`${dist} not found. Run "npm run build" first.`);
	process.exit(2);
}

/** @type {string[]} */
const htmlFiles = [];
(function walk(dir) {
	for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
		const full = path.join(dir, entry.name);
		if (entry.isDirectory()) {
			if (entry.name === 'pagefind') continue;
			walk(full);
		} else if (entry.name.endsWith('.html')) htmlFiles.push(full);
	}
})(dist);

const decode = (s) => s.replace(/&amp;/g, '&').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>');
const idCache = new Map();
function idsOf(file) {
	let ids = idCache.get(file);
	if (!ids) {
		const html = fs.readFileSync(file, 'utf8');
		ids = new Set([...html.matchAll(/\s(?:id|name)="([^"]+)"/g)].map((m) => decode(m[1])));
		idCache.set(file, ids);
	}
	return ids;
}

/** Map a site pathname (with base) to a file in dist, or null. */
function resolveFile(pathname) {
	let rel = pathname;
	if (base) {
		if (rel !== base && !rel.startsWith(base + '/')) return { file: null, reason: 'outside base path' };
		rel = rel.slice(base.length);
	}
	rel = decodeURIComponent(rel);
	const target = path.join(dist, rel);
	if (!path.resolve(target).startsWith(path.resolve(dist))) return { file: null, reason: 'escapes dist' };
	if (rel.endsWith('/') || rel === '') {
		const index = path.join(target, 'index.html');
		return fs.existsSync(index) ? { file: index } : { file: null, reason: 'no such page' };
	}
	if (fs.existsSync(target) && fs.statSync(target).isFile()) return { file: target };
	if (fs.existsSync(path.join(target, 'index.html'))) return { file: null, reason: 'missing trailing slash' };
	return { file: null, reason: 'no such file' };
}

const broken = [];
let checked = 0;
let external = 0;

for (const file of htmlFiles) {
	const html = fs.readFileSync(file, 'utf8');
	const relFile = path.relative(dist, file).split(path.sep).join('/');
	// URL of this page, used to resolve relative references.
	const pageUrl = new URL(
		`${base}/${relFile.replace(/(^|\/)index\.html$/, '$1')}`.replace(/\/{2,}/g, '/'),
		'https://site.invalid',
	);
	const refs = new Set();
	for (const m of html.matchAll(/<(?:a|link|area)\b[^>]*?\shref="([^"]*)"/g)) refs.add(decode(m[1]));
	for (const m of html.matchAll(/<(?:img|script|source|video|audio|iframe)\b[^>]*?\ssrc="([^"]*)"/g)) refs.add(decode(m[1]));
	for (const m of html.matchAll(/\ssrcset="([^"]*)"/g)) {
		for (const part of decode(m[1]).split(',')) {
			const u = part.trim().split(/\s+/)[0];
			if (u) refs.add(u);
		}
	}
	for (const ref of refs) {
		if (!ref || /^(mailto:|tel:|data:|javascript:|blob:)/i.test(ref)) continue;
		let url;
		try {
			url = new URL(ref, pageUrl);
		} catch {
			broken.push({ page: relFile, ref, reason: 'unparseable URL' });
			continue;
		}
		if (url.host !== 'site.invalid') {
			// Absolute URLs that point at this very site are checked like internal links.
			if (url.origin === identity.origin && (!base || url.pathname === base || url.pathname.startsWith(base + '/'))) {
				/* fall through */
			} else {
				external++;
				continue;
			}
		}
		checked++;
		const { file: target, reason } = resolveFile(url.pathname);
		if (!target) {
			broken.push({ page: relFile, ref, reason });
			continue;
		}
		if (url.hash.length > 1 && target.endsWith('.html')) {
			const id = decodeURIComponent(url.hash.slice(1));
			if (!idsOf(target).has(id)) broken.push({ page: relFile, ref, reason: `no element with id "${id}"` });
		}
	}
}

// ---- Translated pages: heading anchors must be the ones of the English page -------------------
// A translated page inherits its heading IDs from the English page (src/lib/inherit-heading-ids.ts).
// Here the result is checked in the built HTML: same IDs, same levels, same order. A page that fails
// did not line up with its English page (the build printed "Heading anchors not inherited" for it).
const headingsOf = (file) => {
	const html = fs.readFileSync(file, 'utf8');
	const main = html.slice(html.indexOf('<main'), html.lastIndexOf('</main>'));
	return [...main.matchAll(/<h([1-6]) id="([^"]*)"/g)].map((m) => `h${m[1]}#${decode(m[2])}`).filter((h) => !h.endsWith('#_top'));
};
const sources = scanDocs(path.join(root, 'src/content/docs'), localeKeys);
let translatedPages = 0;
let translatedAnchors = 0;
for (const [slug, info] of Object.entries(sources)) {
	if (!info.locales.includes('root')) continue;
	const englishFile = path.join(dist, slug, 'index.html');
	if (!fs.existsSync(englishFile)) continue;
	const english = headingsOf(englishFile);
	for (const locale of info.locales) {
		if (locale === 'root') continue;
		const file = path.join(dist, locale, slug, 'index.html');
		if (!fs.existsSync(file)) continue;
		translatedPages++;
		const translated = headingsOf(file);
		translatedAnchors += translated.length;
		const at = english.findIndex((h, i) => h !== translated[i]);
		if (at === -1 && translated.length === english.length) continue;
		const index = at === -1 ? english.length : at;
		broken.push({
			page: path.relative(dist, file).split(path.sep).join('/'),
			ref: `source: ${info.files[locale]}`,
			reason: `heading anchors differ from the English page at heading ${index + 1}: expected ${english[index] ?? 'no more headings'}, found ${translated[index] ?? 'no more headings'}. Keep the headings 1:1 with ${info.files.root}`,
		});
	}
}

if (asJson) {
	console.log(JSON.stringify({ pages: htmlFiles.length, checked, external, translatedPages, translatedAnchors, broken }, null, 2));
} else {
	console.log(`Pages: ${htmlFiles.length}   internal references checked: ${checked}   external (not fetched): ${external}`);
	console.log(`Translated pages: ${translatedPages}   heading anchors compared with the English page: ${translatedAnchors}`);
	if (broken.length) {
		console.log(`\nBroken: ${broken.length}`);
		for (const b of broken) console.log(`  ${b.page}  ->  ${b.ref}   (${b.reason})`);
	} else {
		console.log('No broken internal links.');
	}
}
if (warnOnly && broken.length) {
	console.log(`::warning title=Broken internal links::${broken.length} broken internal link(s) in the built site. Run "npm run check:links" in website/ for the list.`);
	process.exit(0);
}
process.exit(broken.length ? 1 : 0);
