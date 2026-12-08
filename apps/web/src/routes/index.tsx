import { createFileRoute } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { setResponseStatus } from "@tanstack/react-start/server";
import { useEffect } from "react";
import { errorCode } from "@/api/fetcher";
import { getPublicVillage } from "@/api/public/client";
import { BareSiteHeader } from "@/components/site/error-page";
import { SiteFooter } from "@/components/site/footer";
import { SiteHeader } from "@/components/site/header";
import { Hero } from "@/components/site/hero";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";
import { installYoutubeFacade } from "@/lib/youtube-facade";

// During SSR the response must carry 503 so crawlers and the HTML cache skip it.
const markUnavailable = createIsomorphicFn().server(() => {
	setResponseStatus(503);
});

const SEO: Seo = { title: "Beranda", path: "/" };
// Served with 503 until the Village exists.
const UNPREPARED_SEO: Seo = {
	title: "Situs desa belum disiapkan",
	path: "/",
	noindex: true,
};

export const Route = createFileRoute("/")({
	loader: async () => {
		try {
			return { village: await getPublicVillage(), seo: SEO };
		} catch (error) {
			if (errorCode(error) === "village_not_initialized") {
				markUnavailable();
				return { village: null, seo: UNPREPARED_SEO };
			}
			throw error;
		}
	},
	head: seoHead,
	component: Home,
});

function Home() {
	const { village } = Route.useLoaderData();
	useEffect(() => installYoutubeFacade(), []);

	if (!village) {
		return (
			<>
				<BareSiteHeader />
				<main id="konten" className="mx-auto w-[min(100%-2rem,40rem)] py-16">
					<h1 className="text-2xl font-semibold">
						Situs desa belum disiapkan.
					</h1>
				</main>
			</>
		);
	}

	return (
		<>
			<SiteHeader
				name={village.name}
				regency={village.regency}
				province={village.province}
			/>
			<main id="konten">
				<Hero
					name={village.name}
					hero={village.hero}
					overviewHtml={village.overview_html}
				/>
			</main>
			<SiteFooter name={village.name} />
		</>
	);
}
