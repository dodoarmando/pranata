import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import {
	getPublicApbdes,
	getPublicContacts,
	getPublicGovernment,
	getPublicPartners,
	getPublicPopulation,
	getPublicQuickLinks,
	getPublicVillageMap,
	getPublicWelcome,
	listPublicAlbums,
	listPublicAnnouncements,
	listPublicDocuments,
	listPublicEvents,
	listPublicNews,
} from "@/api/public/client";
import type { PublicHolder } from "@/api/public/model";
import { AnnouncementBar } from "@/components/site/home/announcement-bar";
import { ApbdesSummary } from "@/components/site/home/apbdes";
import { ImportantContacts } from "@/components/site/home/contacts";
import { LatestDocuments } from "@/components/site/home/documents";
import { UpcomingEvents } from "@/components/site/home/events";
import { Gallery } from "@/components/site/home/gallery";
import { HomeHero } from "@/components/site/home/hero";
import { LatestNews } from "@/components/site/home/news";
import { OfficeBox } from "@/components/site/home/office";
import { Partners } from "@/components/site/home/partners";
import {
	type HomeFigures,
	Population,
} from "@/components/site/home/population";
import { Region } from "@/components/site/home/region";
import { Tiles } from "@/components/site/home/tiles";
import { Welcome } from "@/components/site/home/welcome";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const SEO: Seo = { title: "Beranda", path: "/" };

// Without the figures per Hamlet, education and occupation, which only
// /penduduk shows.
const homeFigures = ({
	as_of,
	demo,
	people,
	families,
	male,
	female,
	ages,
}: HomeFigures): HomeFigures => ({
	as_of,
	demo,
	people,
	families,
	male,
	female,
	ages,
});

const held = (
	holder: PublicHolder | null | undefined,
): holder is PublicHolder => Boolean(holder?.official);

// Every section's data at once. A 404 or an empty list hides the section
// (D-58); any other error fails the page. The Village comes from the layout.
// Server only (D-08): neither the API client nor this logic ships to the
// browser (lib/site/document-load.ts).
const loadHome = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		const [
			announcements,
			news,
			events,
			albums,
			apbdes,
			map,
			population,
			government,
			welcome,
			documents,
			contacts,
			partners,
			links,
		] = await Promise.all([
			optional(listPublicAnnouncements()),
			optional(listPublicNews({ page: "1" })),
			optional(listPublicEvents({ when: "upcoming" })),
			optional(listPublicAlbums({ page: "1" })),
			optional(getPublicApbdes()),
			// Without the boundary: it can be megabytes of GeoJSON, and loader data
			// is dehydrated into every cached home page. The map fetches it on demand.
			optional(getPublicVillageMap({ boundary: "false" })),
			optional(getPublicPopulation()),
			optional(getPublicGovernment()),
			optional(getPublicWelcome()),
			optional(listPublicDocuments({ page: 1 })),
			optional(getPublicContacts()),
			optional(getPublicPartners()),
			optional(getPublicQuickLinks()),
		]);
		return {
			seo: SEO,
			announcement: announcements?.[0] ?? null,
			news: news?.items.slice(0, 5) ?? [],
			events: events?.items.slice(0, 3) ?? [],
			albums: albums?.items.slice(0, 4) ?? [],
			apbdes,
			map,
			population: population && homeFigures(population),
			// The head and up to three officials; vacant Positions are left out.
			officials: government
				? [
						government.head,
						...government.officials.filter(held).slice(0, 3),
					].filter(held)
				: [],
			welcome,
			documents: documents?.items.slice(0, 3) ?? [],
			contacts:
				contacts
					?.flatMap((group) =>
						group.contacts.map((c) => ({
							...c,
							category: group.category.name,
						})),
					)
					.slice(0, 4) ?? [],
			partners: partners ?? [],
			links: links ?? [],
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/")({
	loader: (ctx) => loadHome(ctx),
	head: seoHead,
	component: Home,
});

// The home page's sections in their fixed order (D-58).
function Home() {
	// The layout renders its pages only once the Village exists.
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const data = Route.useLoaderData();
	if (!village) return null;
	const zone = village.time_zone;

	return (
		<>
			<HomeHero village={village} links={data.links} />
			<div className="home-board">
				<OfficeBox village={village} />
				<AnnouncementBar item={data.announcement} />
			</div>
			<Tiles />
			<LatestNews items={data.news} zone={zone} />
			<UpcomingEvents items={data.events} zone={zone} />
			<Gallery items={data.albums} zone={zone} />
			<ApbdesSummary apbdes={data.apbdes} zone={zone} />
			<Region
				map={data.map}
				name={village.name}
				hasRw={village.settings.region_has_rw}
			/>
			<Population figures={data.population} />
			<Welcome welcome={data.welcome} officials={data.officials} zone={zone} />
			<LatestDocuments items={data.documents} />
			<ImportantContacts items={data.contacts} />
			<Partners items={data.partners} />
		</>
	);
}
