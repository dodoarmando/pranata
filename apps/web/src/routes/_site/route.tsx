import { createFileRoute, Outlet } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { setResponseStatus } from "@tanstack/react-start/server";
import { type CSSProperties, useMemo } from "react";
import { errorCode } from "@/api/fetcher";
import { getPublicVillage, listPublicPages } from "@/api/public/client";
import type { PublicPageLink, VillageProfile } from "@/api/public/model";
import { A11yLauncher } from "@/components/site/a11y-launcher";
import { BareSiteHeader } from "@/components/site/error-page";
import { SiteFooter } from "@/components/site/footer";
import { SiteHeader } from "@/components/site/header";
import { NotFound } from "@/components/site/not-found";
import { buildMenu } from "@/lib/site/menu";
import { seoHead } from "@/lib/site/route-options";

// During SSR the response must carry 503 so crawlers and the HTML cache skip it.
const markUnavailable = createIsomorphicFn().server(() => {
	setResponseStatus(503);
});

type SiteData = { village: VillageProfile | null; menuPages: PublicPageLink[] };

// Every public page sits in this layout: it loads the Village and the menu's
// Pages once, and renders the header, the footer and the accessibility panel.
export const Route = createFileRoute("/_site")({
	loader: async (): Promise<SiteData> => {
		try {
			const [village, menuPages] = await Promise.all([
				getPublicVillage(),
				listPublicPages(),
			]);
			return { village, menuPages };
		} catch (error) {
			if (errorCode(error) === "village_not_initialized") {
				markUnavailable();
				return { village: null, menuPages: [] };
			}
			throw error;
		}
	},
	head: seoHead,
	component: SiteLayout,
	notFoundComponent: NotFound,
});

const SKIP_LINK =
	"sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-4 focus:z-[70] focus:rounded-sm focus:bg-primary focus:px-4 focus:py-2 focus:text-primary-foreground";

function SiteLayout() {
	const { village, menuPages } = Route.useLoaderData();
	const menu = useMemo(() => buildMenu(menuPages), [menuPages]);

	if (!village) return <Unprepared />;

	const colour = village.settings.primary_colour;
	return (
		<div
			className="site flex min-h-dvh flex-col bg-background text-foreground"
			style={colour ? ({ "--primary": colour } as CSSProperties) : undefined}
		>
			<a href="#konten" className={SKIP_LINK}>
				Langsung ke konten
			</a>
			<SiteHeader village={village} menu={menu} />
			<main id="konten" className="flex-1">
				<Outlet />
			</main>
			<SiteFooter village={village} />
			<A11yLauncher />
		</div>
	);
}

// Served with 503 until the Village exists.
function Unprepared() {
	return (
		<>
			<BareSiteHeader />
			<main id="konten" className="mx-auto w-[min(100%-2rem,40rem)] py-16">
				<h1 className="text-2xl font-semibold">Situs desa belum disiapkan.</h1>
			</main>
		</>
	);
}
