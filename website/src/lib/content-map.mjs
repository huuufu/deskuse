// @ts-check
/**
 * One source of truth for "which language really has which page".
 *
 * Starlight renders an English fallback at /<locale>/<page>/ for every page that has no translation.
 * Those fallback URLs must not be indexed, must not appear in hreflang sets or in the sitemap.
 * astro.config.mjs (sitemap) and src/route-data.ts (head tags) both use this scan, so they agree.
 */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const PAGE_RE = /\.(md|mdx)$/i;

/** Tiny front-matter reader: only single-line `key: value` pairs at the top level are understood. */
export function readFrontMatter(source) {
	const m = /^\uFEFF?---\r?\n([\s\S]*?)\r?\n---/.exec(source);
	/** @type {Record<string, string>} */
	const data = {};
	if (!m) return { data, body: source };
	for (const line of m[1].split(/\r?\n/)) {
		const kv = /^([A-Za-z][\w-]*):\s*(.*)$/.exec(line);
		if (!kv) continue;
		let value = kv[2].trim();
		if (/^(['"]).*\1$/.test(value)) {
			const quote = value[0];
			value = value.slice(1, -1);
			value = quote === '"' ? value.replace(/\\(["\\])/g, '$1') : value.replace(/''/g, "'");
		}
		data[kv[1]] = value;
	}
	return { data, body: source.slice(m[0].length) };
}

/**
 * @param {string} docsDir absolute path of src/content/docs
 * @param {string[]} localeKeys non-root locale keys, e.g. ['zh-cn', 'ja']
 * @returns {Record<string, { locales: string[], files: Record<string, string>, title: string, description: string }>}
 *   keyed by slug ('' = home, 'start', 'start/install', …); `locales` lists 'root' and/or locale keys
 *   that have a real (non-draft) source file. `title`/`description` come from the English page.
 */
export function scanDocs(docsDir, localeKeys) {
	/** @type {Record<string, { locales: string[], files: Record<string, string>, title: string, description: string }>} */
	const pages = {};
	const walk = (dir) => {
		for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
			if (entry.name.startsWith('_') || entry.name.startsWith('.')) continue;
			const full = path.join(dir, entry.name);
			if (entry.isDirectory()) walk(full);
			else if (PAGE_RE.test(entry.name)) add(full);
		}
	};
	const add = (file) => {
		const rel = path.relative(docsDir, file).split(path.sep).join('/');
		const parts = rel.replace(PAGE_RE, '').split('/');
		let locale = 'root';
		if (localeKeys.includes(parts[0])) locale = /** @type {string} */ (parts.shift());
		if (parts[parts.length - 1] === 'index') parts.pop();
		const slug = parts.join('/').toLowerCase();
		if (slug === '404') return;
		const { data } = readFrontMatter(fs.readFileSync(file, 'utf8'));
		if (data.draft === 'true') return;
		const page = (pages[slug] ??= { locales: [], files: {}, title: '', description: '' });
		page.locales.push(locale);
		page.files[locale] = rel;
		if (locale === 'root') {
			page.title = data.title ?? '';
			page.description = data.description ?? '';
		}
	};
	if (fs.existsSync(docsDir)) walk(docsDir);
	return pages;
}

/** Split a site pathname (base already removed, no leading slash) into locale key and slug. */
export function splitPath(pathname, localeKeys) {
	const parts = pathname.replace(/^\/+|\/+$/g, '').split('/').filter(Boolean);
	let locale = 'root';
	if (parts.length && localeKeys.includes(parts[0])) locale = /** @type {string} */ (parts.shift());
	return { locale, slug: parts.join('/').toLowerCase() };
}

/**
 * Newest commit time (ms) per docs source file, keyed like `files` above. Empty when git is not
 * available or the files are not committed yet.
 * @returns {Record<string, number>}
 */
export function gitDates(docsDir) {
	/** @type {Record<string, number>} */
	const dates = {};
	try {
		const top = spawnSync('git', ['rev-parse', '--show-toplevel'], { cwd: docsDir, encoding: 'utf8' });
		if (top.error || top.status !== 0) return dates;
		const repoRoot = fs.realpathSync(top.stdout.trim());
		const log = spawnSync('git', ['log', '--format=t:%ct', '--name-only', '-z', '--', docsDir], {
			cwd: repoRoot,
			encoding: 'utf8',
			maxBuffer: 16 * 1024 * 1024,
		});
		if (log.error || log.status !== 0) return dates;
		let current = 0;
		for (const raw of log.stdout.split('\0')) {
			const item = raw.replace(/^\n/, '');
			if (!item) continue;
			if (/^t:\d+$/.test(item)) {
				current = Number(item.slice(2)) * 1000;
				continue;
			}
			const rel = path.relative(fs.realpathSync(docsDir), path.resolve(repoRoot, item)).split(path.sep).join('/');
			if (rel.startsWith('..')) continue;
			dates[rel] = Math.max(dates[rel] ?? 0, current);
		}
	} catch {
		/* no git: no dates */
	}
	return dates;
}
