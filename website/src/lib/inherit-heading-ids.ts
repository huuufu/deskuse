/**
 * Heading anchors that are the same in every language.
 *
 * Heading IDs are generated from the heading text, so a translated page would get different anchors
 * from its English original ("#what-runs-without-asking" vs "#哪些操作无需确认直接执行"). Links such as
 * `../concepts/security-model.md#what-runs-without-asking` would then break on translated pages, and
 * deep links would differ per language.
 *
 * This module wraps the docs content loader. After the pages are rendered it gives every translated
 * page the heading IDs of its English page, by position: the Nth heading of
 * `docs/<locale>/<group>/<slug>.md` gets the ID of the Nth heading of `docs/<group>/<slug>.md`.
 * The IDs are changed in the rendered HTML (heading `id` and Starlight's anchor link) and in the
 * heading list that feeds the table of contents.
 *
 * Why here and not in a Markdown plugin: Astro caches rendered pages per source file. A plugin would
 * bake the English IDs into the cached translation, and a later change of an English heading would
 * not reach an unchanged translation. Working on the content store runs on every sync, is
 * idempotent, and reads the IDs that the real pipeline produced for the English page.
 *
 * Rules:
 *  - Only pages that have an English page at the same path inherit. Pages that exist in one
 *    language only keep their own IDs. Untranslated pages are served from the English entry and are
 *    not touched.
 *  - The headings must line up 1:1 (same number, same order, same levels). If they do not, nothing
 *    is inherited for that page and a warning names the file and the first mismatch; anchors are
 *    never assigned to a page whose structure differs.
 *  - Only `.md` translations can inherit (`.mdx` is compiled later and has no rendered HTML here).
 */
import type { Loader, LoaderContext } from 'astro/loaders';

interface Heading {
	depth: number;
	slug: string;
	text: string;
}

interface Options {
	/** Locale keys other than the root one, e.g. ['zh-cn', 'ja']. These are the folder names. */
	localeKeys: string[];
}

/** Same escaping as Astro uses when it writes attribute values. */
const attr = (value: string) => value.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

const quote = (text: string) => `"${text.length > 60 ? text.slice(0, 57) + '...' : text}"`;

/** Describe the first place where two heading lists stop lining up, or return null when they match. */
export function firstMismatch(translated: Heading[], english: Heading[]): string | null {
	const shared = Math.min(translated.length, english.length);
	for (let i = 0; i < shared; i++) {
		if (translated[i].depth !== english[i].depth) {
			return (
				`heading ${i + 1} is level ${translated[i].depth} (${quote(translated[i].text)}) ` +
				`but the English page has level ${english[i].depth} there (${quote(english[i].text)}, #${english[i].slug})` +
				(translated.length !== english.length ? '; a heading was added or removed at or before this point' : '')
			);
		}
	}
	if (translated.length < english.length) {
		const next = english[shared];
		return (
			`the page ends after ${translated.length} heading(s); English heading ${shared + 1} ` +
			`(level ${next.depth}, ${quote(next.text)}, #${next.slug}) has no counterpart`
		);
	}
	if (translated.length > english.length) {
		const extra = translated[shared];
		return `heading ${shared + 1} (level ${extra.depth}, ${quote(extra.text)}) has no counterpart: the English page has only ${english.length} heading(s)`;
	}
	return null;
}

/**
 * Replace the heading IDs in rendered HTML, in document order. Returns null when the HTML does not
 * contain the headings in the expected form (then nothing is changed).
 */
export function rewriteHeadingIds(html: string, current: Heading[], target: Heading[]): string | null {
	let cursor = 0;
	let out = '';
	for (let i = 0; i < current.length; i++) {
		const tag = `h${current[i].depth}`;
		const open = `<${tag} id="${attr(current[i].slug)}"`;
		const at = html.indexOf(open, cursor);
		if (at === -1) return null;
		out += html.slice(cursor, at) + `<${tag} id="${attr(target[i].slug)}"`;
		cursor = at + open.length;
		// Starlight puts its anchor link right after the heading: </h2><a class="sl-anchor-link" href="#id">
		const close = html.indexOf(`</${tag}>`, cursor);
		if (close === -1) return null;
		const link = `</${tag}><a class="sl-anchor-link" href="#${attr(current[i].slug)}"`;
		if (html.startsWith(link, close)) {
			out += html.slice(cursor, close) + `</${tag}><a class="sl-anchor-link" href="#${attr(target[i].slug)}"`;
			cursor = close + link.length;
		}
	}
	return out + html.slice(cursor);
}

/** Wrap a docs loader so translated pages inherit the heading IDs of their English page. */
export function withInheritedHeadingIds(loader: Loader, { localeKeys }: Options): Loader {
	const englishIdOf = (id: string): string | null => {
		for (const locale of localeKeys) {
			if (id === locale) return 'index';
			if (id.startsWith(locale + '/')) return id.slice(locale.length + 1);
		}
		return null;
	};

	return {
		...loader,
		async load(context: LoaderContext) {
			const { store, logger } = context;
			/** Last warning per file, so a file is reported once until its state changes. */
			const reported = new Map<string, string>();
			let ready = false;

			const warn = (file: string, message: string) => {
				if (reported.get(file) === message) return;
				reported.set(file, message);
				logger.warn(message);
			};

			/** Give one translated entry the heading IDs of its English entry. */
			const inherit = (id: string) => {
				const englishId = englishIdOf(id);
				if (!englishId) return;
				const page = store.get(id);
				const english = store.get(englishId);
				if (!page || !english) return; // a page that exists in this language only keeps its own IDs
				const file = page.filePath ?? id;
				const target = english.rendered?.metadata?.headings as Heading[] | undefined;
				if (!target) return; // the English page is not plain Markdown: nothing to inherit
				if (!page.rendered) {
					if (target.length) {
						warn(file, `Heading anchors not inherited: ${file} is not a .md file. Translations must be plain Markdown (.md) to get the English heading IDs.`);
					}
					return;
				}
				const current = (page.rendered.metadata?.headings ?? []) as Heading[];
				const mismatch = firstMismatch(current, target);
				if (mismatch) {
					warn(
						file,
						`Heading anchors not inherited: ${file} does not line up with ${english.filePath ?? englishId}: ${mismatch}. ` +
							`English has ${target.length} heading(s), this page has ${current.length}. ` +
							'Keep the same number, order and levels of headings as the English page; until then links with English anchors to this page are broken.',
					);
					return;
				}
				reported.delete(file);
				if (current.every((heading, i) => heading.slug === target[i].slug)) return; // already inherited
				const html = rewriteHeadingIds(page.rendered.html, current, target);
				if (html === null) {
					warn(file, `Heading anchors not inherited: ${file}: the rendered HTML does not contain its headings in the expected form.`);
					return;
				}
				// The store skips a `set` whose digest is unchanged, so replace the entry.
				store.delete(id);
				store.set({
					id: page.id,
					data: page.data,
					body: page.body,
					filePath: page.filePath,
					digest: page.digest,
					deferredRender: page.deferredRender,
					assetImports: page.assetImports,
					imageImports: (page as { imageImports?: (string | number)[][] }).imageImports,
					rendered: {
						...page.rendered,
						html,
						metadata: { ...page.rendered.metadata, headings: current.map((heading, i) => ({ ...heading, slug: target[i].slug })) },
					},
				} as Parameters<typeof store.set>[0]);
			};

			const inheritAll = () => {
				for (const id of [...store.keys()]) inherit(id);
			};

			// After the first load (dev server), a changed file is written with `set`: re-apply then.
			const watched = {
				...store,
				set: (entry: Parameters<typeof store.set>[0]) => {
					const changed = store.set(entry);
					if (ready && changed) {
						const id = String(entry.id);
						if (englishIdOf(id)) inherit(id);
						else for (const locale of localeKeys) inherit(id === 'index' ? locale : `${locale}/${id}`);
					}
					return changed;
				},
			};

			await loader.load({ ...context, store: watched });
			inheritAll();
			ready = true;
		},
	};
}
