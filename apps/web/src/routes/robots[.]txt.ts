import { createFileRoute } from "@tanstack/react-router";
import { siteOrigin } from "@/lib/site/origin";

export const Route = createFileRoute("/robots.txt")({
	server: {
		handlers: {
			// Built from the origin alone, so crawlers get it even while the API
			// is down or the Village does not exist yet.
			GET: () => {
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
