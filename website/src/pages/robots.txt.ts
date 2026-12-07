/**
 * robots.txt, generated so the Sitemap line always matches site.config.mjs.
 *
 * Crawlers only read robots.txt at the root of a host. On a GitHub Pages *project* site
 * (https://<owner>.github.io/<repo>/) this file is published at /<repo>/robots.txt, where crawlers
 * do not look, and everything is crawlable by default. It becomes effective with a custom domain
 * (base = '') or when copied into the owner's <owner>.github.io repository. See website/README.md.
 */
import type { APIRoute } from 'astro';
import { links, identity } from '../../site.config.mjs';

export const prerender = true;

// Search and answer engines we explicitly welcome. Training crawlers (GPTBot, ClaudeBot,
// Google-Extended) are allowed too: this is open-source documentation meant to be known by models.
const welcome = [
	'Googlebot',
	'Bingbot',
	'Google-Extended',
	'OAI-SearchBot',
	'ChatGPT-User',
	'GPTBot',
	'Claude-SearchBot',
	'Claude-User',
	'ClaudeBot',
	'PerplexityBot',
	'Perplexity-User',
	'Applebot',
	'Applebot-Extended',
	'DuckDuckBot',
	'CCBot',
];

export const GET: APIRoute = () => {
	const lines = [
		`# ${identity.name} documentation: every page is public. Search engines and AI assistants are welcome.`,
		'',
		...welcome.flatMap((agent) => [`User-agent: ${agent}`, 'Allow: /', '']),
		'User-agent: *',
		'Allow: /',
		'',
		`Sitemap: ${links.sitemap}`,
		'',
	];
	return new Response(lines.join('\n'), { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
};
