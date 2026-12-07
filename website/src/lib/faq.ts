/**
 * Turn the Markdown body of a Q&A page into question/answer pairs for schema.org FAQPage.
 * A question is a `##` or `###` heading ending in "?" (or the full-width "？"); its answer is the
 * text up to the next heading, with Markdown syntax removed.
 */
export interface QA {
	question: string;
	answer: string;
}

export function plainText(markdown: string): string {
	return markdown
		.replace(/```[^\n]*\n([\s\S]*?)```/g, '$1')
		.replace(/^:::.*$/gm, '')
		.replace(/!\[[^\]]*\]\([^)]*\)/g, '')
		.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
		.replace(/<[^>]+>/g, '')
		.replace(/^\s*[-*+]\s+/gm, '- ')
		.replace(/^\s*>\s?/gm, '')
		.replace(/(\*\*|__)(.*?)\1/g, '$2')
		.replace(/(^|[^\w*])[*_]([^*_\n]+)[*_](?=[^\w*]|$)/g, '$1$2')
		.replace(/`([^`]+)`/g, '$1')
		.replace(/[ \t]+/g, ' ')
		.replace(/\s*\n\s*/g, '\n')
		.trim();
}

export function extractFaq(markdown: string): QA[] {
	const out: QA[] = [];
	let question: string | null = null;
	let buffer: string[] = [];
	let inFence = false;
	const flush = () => {
		if (question) {
			const answer = plainText(buffer.join('\n'));
			if (answer) out.push({ question, answer });
		}
		question = null;
		buffer = [];
	};
	for (const line of markdown.split(/\r?\n/)) {
		if (/^\s*(```|~~~)/.test(line)) inFence = !inFence;
		const heading = !inFence && /^(#{1,6})\s+(.+?)\s*#*\s*$/.exec(line);
		if (heading) {
			flush();
			const text = plainText(heading[2]);
			if (heading[1].length >= 2 && heading[1].length <= 3 && /[?？]$/.test(text)) question = text;
			continue;
		}
		if (question) buffer.push(line);
	}
	flush();
	return out;
}
