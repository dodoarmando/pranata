import { createFileRoute } from "@tanstack/react-router";
import { getPublicPopulation, getPublicSitemap } from "@/api/public/client";
import { optional } from "@/lib/site/optional";
import { siteOrigin } from "@/lib/site/origin";
import { ifPrepared, unprepared } from "@/lib/site/unprepared";
import { xmlEscape } from "@/lib/site/xml";

const FIXED = [
	"/",
	"/profil",
	"/wilayah",
	"/pemerintahan",
	"/apbdes",
	"/indeks-desa",
	"/berita",
	"/pengumuman",
	"/agenda",
	"/galeri",
	"/dokumen",
	"/kontak",
];

const DETAIL_PATHS: Record<string, string> = {
	news_post: "/berita/",
	page: "/halaman/",
	album: "/galeri/",
	event: "/agenda/",
	announcement: "/pengumuman/",
};

export const Route = createFileRoute("/sitemap.xml")({
	server: {
		handlers: {
			GET: async () => {
				const sitemap = await ifPrepared(getPublicSitemap);
				if (!sitemap) return unprepared();
				// The population page exists only while there are figures (D-89).
				const figures = await optional(getPublicPopulation());
				const paths = figures ? [...FIXED, "/penduduk"] : FIXED;
				const origin = siteOrigin();
				const urls = [
					...paths.map(
						(path) => `<url><loc>${xmlEscape(`${origin}${path}`)}</loc></url>`,
					),
					...sitemap.entries.flatMap((entry) => {
						const prefix = DETAIL_PATHS[entry.kind];
						if (!prefix) return [];
						const loc = xmlEscape(`${origin}${prefix}${entry.slug}`);
						return `<url><loc>${loc}</loc><lastmod>${entry.updated_at}</lastmod></url>`;
					}),
				];
				const xml = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join("\n")}\n</urlset>\n`;
				return new Response(xml, {
					headers: {
						"content-type": "application/xml; charset=utf-8",
						"cache-control": "public, max-age=300",
					},
				});
			},
		},
	},
});
