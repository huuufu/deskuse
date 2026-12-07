import { defineCollection } from 'astro:content';
import { z } from 'astro/zod';
import { docsLoader, i18nLoader } from '@astrojs/starlight/loaders';
import { docsSchema, i18nSchema } from '@astrojs/starlight/schema';
import { localeKeys } from '../site.config.mjs';
import { withInheritedHeadingIds } from './lib/inherit-heading-ids';

export const collections = {
	docs: defineCollection({
		// Translated pages get the heading IDs of their English page, by position (see the module).
		loader: withInheritedHeadingIds(docsLoader(), { localeKeys }),
		schema: docsSchema({
			extend: z.object({
				/**
				 * `faq: true` marks a page of questions and answers. Every `##`/`###` heading that ends
				 * with a question mark, together with the text below it, is published as schema.org
				 * FAQPage structured data. See CONTENT_GUIDE.md.
				 */
				faq: z.boolean().optional(),
				/** Internal: set only on the three landing pages (index.mdx). */
				landing: z.boolean().optional(),
			}),
		}),
	}),
	// Extra UI strings used by this site's own components (footer, notices): src/content/i18n/<lang>.json
	i18n: defineCollection({
		loader: i18nLoader(),
		schema: i18nSchema({
			extend: z.object({
				'gwu.footer.notice': z.string().optional(),
				'gwu.footer.source': z.string().optional(),
				'gwu.footer.nav': z.string().optional(),
				'gwu.footer.docs': z.string().optional(),
				'gwu.footer.issues': z.string().optional(),
				'gwu.footer.llms': z.string().optional(),
			}),
		}),
	}),
};
