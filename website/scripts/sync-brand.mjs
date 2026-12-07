// Copies the icons that must live at fixed public URLs from ../assets/brand into public/.
// Runs before every build (npm "prebuild"), so the committed copies can never drift from the brand folder.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const brand = path.resolve(root, '../assets/brand');
const pub = path.join(root, 'public');

const copies = [
	['favicon.svg', 'favicon.svg'],
	['icon.ico', 'favicon.ico'],
	['icon-256.png', 'apple-touch-icon.png'],
	['icon-512.png', 'icon-512.png'],
];

if (!fs.existsSync(brand)) {
	console.warn(`[sync-brand] ${brand} not found; keeping the copies already in public/.`);
	process.exit(0);
}
fs.mkdirSync(pub, { recursive: true });
for (const [from, to] of copies) {
	const src = path.join(brand, from);
	const dst = path.join(pub, to);
	if (!fs.existsSync(src)) {
		console.warn(`[sync-brand] missing ${from}`);
		continue;
	}
	const data = fs.readFileSync(src);
	if (!fs.existsSync(dst) || !fs.readFileSync(dst).equals(data)) {
		fs.writeFileSync(dst, data);
		console.log(`[sync-brand] ${from} -> public/${to}`);
	}
}
