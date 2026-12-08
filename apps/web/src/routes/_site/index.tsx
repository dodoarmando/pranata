import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { useEffect } from "react";
import { Hero } from "@/components/site/hero";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";
import { installYoutubeFacade } from "@/lib/youtube-facade";

const SEO: Seo = { title: "Beranda", path: "/" };

export const Route = createFileRoute("/_site/")({
	loader: () => ({ seo: SEO }),
	head: seoHead,
	component: Home,
});

function Home() {
	// The layout renders its pages only once the Village exists.
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	useEffect(() => installYoutubeFacade(), []);
	if (!village) return null;

	return (
		<Hero
			name={village.name}
			hero={village.hero}
			overviewHtml={village.overview_html}
		/>
	);
}
