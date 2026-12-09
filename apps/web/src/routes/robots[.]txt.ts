import { createFileRoute } from "@tanstack/react-router";
import { getPublicVillage } from "@/api/public/client";
import { siteOrigin } from "@/lib/site/origin";
import { ifPrepared, unprepared } from "@/lib/site/unprepared";

export const Route = createFileRoute("/robots.txt")({
	server: {
		handlers: {
			GET: async () => {
				if (!(await ifPrepared(getPublicVillage))) return unprepared();
				const body = `User-agent: *\nDisallow: /admin\nDisallow: /masuk\nDisallow: /akses\nSitemap: ${siteOrigin()}/sitemap.xml\n`;
				return new Response(body, {
					headers: {
						"content-type": "text/plain; charset=utf-8",
						"cache-control": "public, max-age=300",
					},
				});
			},
		},
	},
});
