// @ts-check
/**
 * Image captions in plain Markdown.
 *
 * Writers put a caption under an image as a paragraph that is one emphasised sentence:
 *
 *     ![Alt text](../../../assets/docs/start/console-ready.webp)
 *
 *     *The local console after the public address is ready.*
 *
 * That renders on GitHub as an italic line. On the site this plugin marks such a paragraph with the
 * class `gwu-caption` (styled in src/styles/docs.css: smaller, muted, upright), and the paragraph
 * that holds the image with `gwu-figure`. Only a paragraph that directly follows an image paragraph
 * and contains nothing but the emphasised text is treated as a caption.
 */
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const isBlank = (node) => node.type === 'text' && !String(node.value ?? '').trim();
const elements = (node) => (node.children ?? []).filter((child) => !isBlank(child));

/**
 * @param {{ docsDir: string }} opts
 * @returns {(ctx: { fileURL?: URL }) => any}
 */
export function imageCaptions({ docsDir }) {
	const docsRoot = path.resolve(docsDir);
	return ({ fileURL }) => {
		if (!fileURL) return;
		if (!path.resolve(fileURLToPath(fileURL)).startsWith(docsRoot + path.sep)) return;
		return {
			name: 'gwu-image-captions',
			element: [
				{
					filter: ['p'],
					visit(node, ctx) {
						const own = elements(node);
						if (own.length !== 1 || own[0].type !== 'element' || own[0].tagName !== 'em') return;
						const parent = ctx.parent(node);
						const index = ctx.indexOf(node);
						if (!parent || index === undefined) return;
						// the nearest element before this paragraph must be a paragraph with an image
						let previous;
						for (let i = index - 1; i >= 0; i--) {
							const sibling = parent.children[i];
							if (isBlank(sibling)) continue;
							previous = sibling;
							break;
						}
						if (!previous || previous.type !== 'element' || previous.tagName !== 'p') return;
						if (!elements(previous).some((child) => child.type === 'element' && child.tagName === 'img')) return;
						ctx.setProperty(node, 'className', ['gwu-caption']);
						ctx.setProperty(previous, 'className', ['gwu-figure']);
					},
				},
			],
		};
	};
}
