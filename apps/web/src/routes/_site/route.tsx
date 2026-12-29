import { createFileRoute, Outlet } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { setResponseStatus } from "@tanstack/react-start/server";
import { type CSSProperties, useEffect, useMemo } from "react";
import { errorCode } from "@/api/fetcher";
import {
	getPublicPopulation,
	getPublicVillage,
	listPublicPages,
} from "@/api/public/client";
import type { PublicPageLink, VillageProfile } from "@/api/public/model";
import { BareSiteHeader, ErrorPage } from "@/components/site/error-page";
import { SiteFooter } from "@/components/site/footer";
import { SiteHeader } from "@/components/site/header";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { listenForEscape } from "@/lib/site/escape";
import { buildMenu } from "@/lib/site/menu";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";

type SiteData = {
	village: VillageProfile | null;
	menuPages: PublicPageLink[];
	// Only whether there are figures: not the figures in every page's HTML.
	hasFigures: boolean;
};

// The Village, the menu's Pages and whether there are figures; an unprepared
// site answers 503, so crawlers and the HTML cache skip it. Server only (D-08):
// neither the API client nor this logic ships to the browser
// (lib/site/document-load.ts).
const loadSite = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget): Promise<SiteData> => {
		try {
			const [village, menuPages, figures] = await Promise.all([
				getPublicVillage(),
				listPublicPages(),
				optional(getPublicPopulation()),
			]);
			return { village, menuPages, hasFigures: figures !== null };
		} catch (error) {
			if (errorCode(error) === "village_not_initialized") {
				setResponseStatus(503);
				return { village: null, menuPages: [], hasFigures: false };
			}
			throw error;
		}
	})
	.client(loadDocument);

// Every public page sits in this layout: it loads the Village and the menu's
// entries once (an unprepared site answers 503, so crawlers and the HTML cache
// skip it), and renders the header and the footer.
// It has no notFoundComponent: the router modulepreloads a route's split
// not-found chunk on every page it matches, and as the boundary it would
// replace the whole layout anyway. Routes that throw notFound() set their own
// (see $.tsx); anything else falls to the router's lazy default.
export const Route = createFileRoute("/_site")({
	// The error page joins the loader and the layout in one chunk, so no page
	// modulepreloads a chunk for it.
	codeSplitGroupings: [["loader", "component", "errorComponent"]],
	loader: (ctx) => loadSite(ctx),
	head: seoHead,
	component: SiteLayout,
	// A failed layout has no header to show the error under: the whole page.
	// A page that fails inside the layout gets the router's default instead.
	errorComponent: ErrorPage,
});

function SiteLayout() {
	const { village, menuPages, hasFigures } = Route.useLoaderData();
	const menu = useMemo(
		() => buildMenu(menuPages, hasFigures),
		[menuPages, hasFigures],
	);
	useEffect(() => listenForEscape(), []);

	if (!village) return <Unprepared />;

	const colour = village.settings.primary_colour;
	return (
		<div
			className="site"
			style={colour ? ({ "--primary": colour } as CSSProperties) : undefined}
		>
			<a href="#konten" className="site-skip">
				Langsung ke konten
			</a>
			<SiteHeader village={village} menu={menu} />
			<main id="konten">
				<Outlet />
			</main>
			<SiteFooter village={village} />
		</div>
	);
}

// Served with 503 until the Village exists.
function Unprepared() {
	return (
		<>
			<BareSiteHeader />
			<main id="konten" className="mx-auto w-[min(100%-2rem,40rem)] py-16">
				<h1 className="site-display text-3xl">Situs desa belum disiapkan.</h1>
			</main>
		</>
	);
}
