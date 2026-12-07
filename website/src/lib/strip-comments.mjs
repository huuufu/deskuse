// @ts-check
/**
 * Keeps editorial notes out of the published pages.
 *
 * Writers may leave notes for each other as HTML comments in the Markdown source, for example
 * `<!-- re-check after the console redesign -->`.
 * Markdown passes HTML comments through, so without this plugin they would be readable in the page
 * source of the public site (and by crawlers). This plugin removes every HTML comment from the
 * rendered docs pages. The notes stay in the source files, where they belong.
 */
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ONLY_COMMENTS = /^(?:\s*<!--[\s\S]*?-->\s*)+$/;
const COMMENT = /<!--[\s\S]*?-->/g;

/**
 * @param {{ docsDir: string }} opts
 * @returns {(ctx: { fileURL?: URL }) => any}
 */
export function stripHtmlComments({ docsDir }) {
	const docsRoot = path.resolve(docsDir);
	return ({ fileURL }) => {
		if (!fileURL) return;
		if (!path.resolve(fileURLToPath(fileURL)).startsWith(docsRoot + path.sep)) return;
		return {
			name: 'gwu-strip-html-comments',
			comment(node, ctx) {
				ctx.removeNode(node);
			},
			// Raw HTML from the Markdown source: a comment on its own, or a comment inside an HTML block.
			raw(node, ctx) {
				const value = String(node.value ?? '');
				if (!value.includes('<!--')) return;
				if (ONLY_COMMENTS.test(value)) ctx.removeNode(node);
				else ctx.replaceNode(node, { type: 'raw', value: value.replace(COMMENT, '') });
			},
		};
	};
}
