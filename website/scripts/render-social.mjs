// Renders the social images from their source, ../assets/social-preview.html:
//   ../assets/social-preview.png   1280 x 640   GitHub repository card (English)
//   public/og/<locale>.png         1200 x 630   Open Graph / X card, one per language
//
// The texts come from src/i18n/landing/<locale>.ts (meta.og* beside the picture, demo.* inside the window), so the
// images always say what the landing page says. Rendering needs a Chromium-based browser that is
// already installed (Edge or Chrome) and the `playwright-core` package, which is deliberately not a
// dependency of the site:
//
//   npm install --no-save playwright-core        (or point --playwright at a folder that has it)
//   node scripts/render-social.mjs [--playwright <folder containing node_modules/playwright-core>]
//
// Needs Node 22.18+ (it imports the .ts dictionaries directly).
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { identity, locales } from '../site.config.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const source = path.resolve(root, '../assets/social-preview.html');
const argv = process.argv.slice(2);
const pwDir = argv.includes('--playwright') ? path.resolve(argv[argv.indexOf('--playwright') + 1]) : root;

let chromium;
try {
	({ chromium } = createRequire(path.join(pwDir, 'package.json'))('playwright-core'));
} catch {
	console.error(`playwright-core not found from ${pwDir}. Run "npm install --no-save playwright-core" or pass --playwright <folder>.`);
	process.exit(2);
}

const ctx = { name: identity.name, binary: identity.binary, license: identity.license };
async function copyFor(localeKey) {
	const file = path.join(root, 'src/i18n/landing', `${localeKey === 'root' ? 'en' : localeKey}.ts`);
	if (!fs.existsSync(file)) return null;
	const mod = await import(pathToFileURL(file).href);
	const copy = mod.default(ctx);
	// meta = the texts beside the picture; demo = the words inside the app window.
	return { ...copy.meta, demo: copy.demo };
}

let browser;
for (const channel of ['msedge', 'chrome']) {
	try {
		browser = await chromium.launch({ channel, headless: true });
		break;
	} catch {
		/* try the next browser */
	}
}
if (!browser) {
	console.error('Neither Microsoft Edge nor Google Chrome could be started.');
	process.exit(2);
}

async function render({ out, width, height, lang, meta }) {
	const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1, colorScheme: 'dark' });
	const hash = new URLSearchParams({
		w: String(width),
		h: String(height),
		lang,
		name: identity.name,
		tagline: meta.ogTagline,
		sub: meta.ogSub,
		title: meta.demo.windowTitle,
		dialog: meta.demo.dialogTitle,
		file: meta.demo.fileLabel,
		save: meta.demo.save,
		cancel: meta.demo.cancel,
	});
	await page.goto(`${pathToFileURL(source).href}#${hash}`);
	await page.waitForLoadState('load');
	fs.mkdirSync(path.dirname(out), { recursive: true });
	await page.screenshot({ path: out, type: 'png', clip: { x: 0, y: 0, width, height } });
	await page.close();
	console.log(`${path.relative(path.resolve(root, '..'), out)}  ${width}x${height}  ${(fs.statSync(out).size / 1024).toFixed(0)} KB`);
}

const en = await copyFor('root');
await render({ out: path.resolve(root, '../assets/social-preview.png'), width: 1280, height: 640, lang: 'en', meta: en });
for (const [key, locale] of Object.entries(locales)) {
	const meta = await copyFor(key);
	if (!meta) continue; // no dictionary: the site falls back to the English image
	await render({ out: path.join(root, 'public/og', `${key === 'root' ? 'en' : key}.png`), width: 1200, height: 630, lang: locale.lang, meta });
}
await browser.close();
