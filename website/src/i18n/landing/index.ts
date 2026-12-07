import { identity } from '../../../site.config.mjs';
import type { Landing, LandingContext } from './types';

export type { Landing } from './types';

const ctx: LandingContext = { name: identity.name, binary: identity.binary, license: identity.license };

// One module per locale key ('en' for the root). A locale without a file falls back to English.
const modules = import.meta.glob<{ default: (c: LandingContext) => Landing }>(['./*.ts', '!./index.ts', '!./types.ts'], { eager: true });
const cache = new Map<string, Landing>();

/** Landing copy for a locale key from site.config.mjs ('root', 'zh-cn', 'ja', …). */
export function getLanding(localeKey: string | undefined): Landing {
	const key = !localeKey || localeKey === 'root' ? 'en' : localeKey;
	const hit = cache.get(key);
	if (hit) return hit;
	const mod = modules[`./${key}.ts`] ?? modules['./en.ts'];
	const landing = mod.default(ctx);
	cache.set(key, landing);
	return landing;
}

/** Minimal inline markup for dictionary strings: `code` and **bold**. Everything else is escaped. */
export function rich(text: string): string {
	return text
		.replace(/&/g, '&amp;')
		.replace(/</g, '&lt;')
		.replace(/>/g, '&gt;')
		.replace(/`([^`]+)`/g, '<code>$1</code>')
		.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
}
