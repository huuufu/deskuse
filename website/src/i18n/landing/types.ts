/**
 * Shape of the landing-page copy. One file per language (en.ts, zh-cn.ts, ja.ts) exports a
 * function that returns this object. Strings may use `code` and **bold**; nothing else.
 * Every product claim on the landing page lives in these files, so aligning the copy is a text edit.
 *
 * The English copy is the original; the translations follow it and use the same terms as the
 * translated docs pages. Three docs pages own facts that the landing page only summarizes, and they win when
 * the two differ:
 *   - concepts/security-model.md#what-runs-without-asking   -> `safety`
 *   - compare/index.md                                      -> `compare`
 *   - clients/index.md                                      -> `works`
 * UI labels of the app are not quoted here (they are still changing); controls are described by function.
 */
export interface Card {
	title: string;
	body: string;
}

export interface LinkCard extends Card {
	link: string;
	/** Docs path inside the site, e.g. 'start/quickstart/'. */
	href: string;
}

export interface Landing {
	meta: {
		/** <title> of the landing page (about 50-60 characters). */
		title: string;
		/** Meta description and JSON-LD description. */
		description: string;
		/** Alt text of the social image. */
		ogAlt: string;
		/** Text drawn on the social image. A "\n" forces a line break in the tagline. */
		ogTagline: string;
		ogSub: string;
	};
	hero: {
		eyebrow: string;
		title: string;
		lead: string;
		download: string;
		safety: string;
		quickStart: string;
		github: string;
		smallPrint: string;
		smallPrintLink: string;
	};
	/**
	 * Words of the hero illustration (and of the social images). Same picture as the README hero:
	 * an AI client panel, an MCP link and an app window with numbered marks inside the amber border.
	 */
	demo: {
		/** Accessible description of the illustration. */
		alt: string;
		caption: string;
		clientLabel: string;
		prompt: string;
		mcp: string;
		/** Generic window title. Never a third-party product name. */
		windowTitle: string;
		dialogTitle: string;
		fileLabel: string;
		save: string;
		cancel: string;
		/** Three captions: sees, acts, stop. */
		captions: [string, string, string];
		/** For the picture or clip that takes the place of the illustration: what it shows, and the
		 * line below it. */
		mediaAlt: string;
		mediaCaption: string;
	};
	works: {
		label: string;
		items: string[];
		footnote: string;
		link: string;
	};
	what: {
		heading: string;
		body: string[];
		termsHeading: string;
		terms: { term: string; def: string }[];
	};
	caps: {
		heading: string;
		items: Card[];
	};
	connect: {
		heading: string;
		cards: LinkCard[];
	};
	safety: {
		heading: string;
		lead: string;
		cols: [string, string, string];
		/** Four rows: runs / runs and never asks / asks in strict approvals / denied. */
		rows: [string, string, string][];
		/** Link under the table to the page that owns it. */
		tableLink: string;
		points: Card[];
		links: { label: string; href: string }[];
	};
	how: {
		heading: string;
		/** Five steps; their numbers are the blue numbers in the diagram. */
		steps: Card[];
		/** Words of the diagram. Same structure as the README's how-it-works picture. */
		diagram: {
			label: string;
			colClient: string;
			client: string;
			samePc: string;
			hosted: string;
			stdio: string;
			tunnel: string;
			https: string;
			colServer: string;
			server: string;
			checks: string;
			checksBody: string;
			policy: string;
			denied: string;
			asks: string;
			runs: string;
			policyNote: string;
			colPc: string;
			desktop: string;
			see: string;
			seeBody: string;
			act: string;
			actBody: string;
			other: string;
			you: string;
			stop: string;
			console: string;
			yield: string;
			result: string;
		};
	};
	quick: {
		heading: string;
		lead: string;
		steps: (Card & { code?: string; lang?: string; codeTitle?: string })[];
		tip: string;
		link: string;
	};
	not: {
		heading: string;
		items: string[];
	};
	compare: {
		heading: string;
		lead: string;
		/** First column header is empty; the others may link to the project. */
		cols: { label: string; href?: string }[];
		rows: string[][];
		legend: string;
		link: string;
	};
	faq: {
		heading: string;
		items: { q: string; a: string }[];
		link: string;
	};
	cta: {
		heading: string;
		body: string;
	};
	footer: {
		updated: string;
	};
}

export interface LandingContext {
	/** Product name from site.config.mjs. */
	name: string;
	/** Executable name without extension. */
	binary: string;
	license: string;
}
