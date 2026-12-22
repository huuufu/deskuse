// @ts-check
/**
 * Dark-theme variants of images, by file name.
 *
 * A page references one image, as usual:
 *
 *     ![Alt text](../../../assets/docs/start/console-ready.webp)
 *
 * If a file with the same name plus `-dark` exists next to it (`console-ready-dark.webp`), this plugin
 * puts a second `<img>` for that file right after the first one, with the same alt text and title.
 * The first gets the attribute `data-gwu-theme="light"`, the second `data-gwu-theme="dark"`, and
 * src/styles/docs.css shows the one that matches the theme. (An attribute, not a class: Astro's
 * Markdown image step would repeat a class as a stray `className` attribute.) Nothing changes in
 * the Markdown source, so the page also reads correctly on GitHub (which shows the plain file).
 *
 * Details that matter:
 * - Both images go through Astro's image pipeline (the dark path is added to the list of local
 *   images of the page), so both get width, height and lazy loading. A lazily loaded image that is
 *   not displayed is not downloaded, so a reader fetches only the picture for the theme in use.
 * - The theme attribute is set by an inline script in the page head before the first paint, and the
 *   two files must have the same pixel size: no flash and no layout shift.
 * - The check for the `-dark` file happens when the page is rendered. After adding a dark file to a
 *   page that did not change, restart the dev server (`npm run build:ci` always renders afresh).
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const IMAGE = /^(.*?)(\.(?:png|jpe?g|webp|avif|gif))$/i;
const ATTR = 'data-gwu-theme';

/**
 * @param {{ docsDir: string }} opts
 * @returns {(ctx: { fileURL?: URL }) => any}
 */
export function themedImages({ docsDir }) {
	const docsRoot = path.resolve(docsDir);
	return ({ fileURL }) => {
		if (!fileURL) return;
		const file = path.resolve(fileURLToPath(fileURL));
		if (!file.startsWith(docsRoot + path.sep)) return;
		return {
			name: 'gwu-themed-images',
			element: [
				{
					filter: ['img'],
					visit(node, ctx) {
						const props = node.properties ?? {};
						if (props[ATTR]) return;
						const rawSrc = typeof props.src === 'string' ? props.src : '';
						if (!rawSrc || URL.canParse(rawSrc) || rawSrc.startsWith('/')) return;
						const src = decodeURI(rawSrc);
						const match = IMAGE.exec(src);
						if (!match || /-dark$/i.test(match[1])) return;
						const darkSrc = `${match[1]}-dark${match[2]}`;
						if (!fs.existsSync(path.resolve(path.dirname(file), darkSrc))) return;
						// Astro processes the images listed here (width, height, optimized file).
						const local = /** @type {any} */ (ctx.data)?.astro?.localImagePaths;
						if (!local?.has(src)) return;
						local.add(darkSrc);
						ctx.setProperty(node, ATTR, 'light');
						ctx.insertAfter(node, {
							type: 'element',
							tagName: 'img',
							properties: { ...props, src: encodeURI(darkSrc), [ATTR]: 'dark' },
							children: [],
						});
					},
				},
			],
		};
	};
}
