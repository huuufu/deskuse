// @ts-check
/**
 * Lets docs pages link to each other the GitHub way: a relative path to the .md file.
 *
 *     [Claude Code](../clients/claude-code.md#stdio)
 *
 * On GitHub that link opens the Markdown file. On the site, this plugin rewrites it to the page URL
 * (base path and language prefix included). Links that are not relative .md/.mdx paths are untouched.
 */
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const MD_LINK = /^([^#?]*\.mdx?)([?#].*)?$/i;

/**
 * @param {{ docsDir: string, base: string, localeKeys: string[] }} opts
 * @returns {(ctx: { fileURL?: URL }) => any}
 */
export function relativeMarkdownLinks({ docsDir, base, localeKeys }) {
	const docsRoot = path.resolve(docsDir);
	const prefix = base.replace(/\/+$/, '');
	return ({ fileURL }) => {
		if (!fileURL) return;
		const file = fileURLToPath(fileURL);
		if (!path.resolve(file).startsWith(docsRoot + path.sep)) return;
		return {
			name: 'gwu-relative-md-links',
			element: [
				{
					filter: ['a'],
					visit(node, ctx) {
						const href = node.properties?.href;
						if (typeof href !== 'string') return;
						if (/^([a-z][a-z0-9+.-]*:|\/|#)/i.test(href)) return;
						const m = MD_LINK.exec(href);
						if (!m) return;
						const target = path.resolve(path.dirname(file), decodeURIComponent(m[1]));
						const rel = path.relative(docsRoot, target).split(path.sep).join('/');
						if (rel.startsWith('..')) return;
						const parts = rel.replace(/\.mdx?$/i, '').split('/');
						let locale = '';
						if (localeKeys.includes(parts[0])) locale = parts.shift() + '/';
						if (parts[parts.length - 1] === 'index') parts.pop();
						const slug = parts.join('/').toLowerCase();
						ctx.setProperty(node, 'href', `${prefix}/${locale}${slug ? slug + '/' : ''}${m[2] ?? ''}`);
					},
				},
			],
		};
	};
}
