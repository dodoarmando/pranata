import { createFileRoute } from "@tanstack/react-router";
import { getPublicVillage, listPublicNews } from "@/api/public/client";
import { siteOrigin } from "@/lib/site/origin";
import { ifPrepared, unprepared } from "@/lib/site/unprepared";
import { xmlEscape } from "@/lib/site/xml";

export const Route = createFileRoute("/rss.xml")({
	server: {
		handlers: {
			GET: async () => {
				const loaded = await ifPrepared(async () => ({
					village: await getPublicVillage(),
					news: await listPublicNews({ page: "1" }),
				}));
				if (!loaded) return unprepared();
				const origin = siteOrigin();
				const title = xmlEscape(`Berita Desa ${loaded.village.name}`);
				const items = loaded.news.items.map((post) => {
					const link = xmlEscape(`${origin}/berita/${post.slug}`);
					return `<item><title>${xmlEscape(post.title)}</title><link>${link}</link><guid>${link}</guid><pubDate>${new Date(post.published_at).toUTCString()}</pubDate><description>${xmlEscape(post.excerpt)}</description><category>${xmlEscape(post.category.name)}</category></item>`;
				});
				const xml = `<?xml version="1.0" encoding="UTF-8"?>\n<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">\n<channel>\n<title>${title}</title>\n<link>${xmlEscape(origin)}</link>\n<atom:link href="${xmlEscape(`${origin}/rss.xml`)}" rel="self" type="application/rss+xml"/>\n<description>${title}</description>\n<language>id</language>\n${items.join("\n")}\n</channel>\n</rss>\n`;
				return new Response(xml, {
					headers: {
						"content-type": "application/rss+xml; charset=utf-8",
						"cache-control": "public, max-age=300",
					},
				});
			},
		},
	},
});
