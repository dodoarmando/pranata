import { siteOrigin } from "./origin";
import { CACHED_SEARCH_KEYS, type CachedSearchKey } from "./search-keys";
import {
	buildHead,
	notFoundHead,
	type Seo,
	type SeoVillage,
	unpreparedHead,
} from "./seo";

// Route options that stay in the entry chunk (head, validateSearch,
// loaderDeps) are references to these shared functions, so each public route
// adds only its path and lazy import to the entry (D-08).

type HeadContext = {
	matches: { routeId: string; loaderData?: unknown }[];
	match?: { status: string };
	loaderData?: unknown;
};

function field<T>(data: unknown, key: string): T | undefined {
	return data && typeof data === "object"
		? ((data as Record<string, unknown>)[key] as T | undefined)
		: undefined;
}

// The public site's layout route (routes/_site/route.tsx); its loader
// answers the Village for every page under it.
const SITE_LAYOUT_ID = "/_site";

// The Village comes from the layout's loader, or else from the route's own
// loader data.
function villageOf(ctx: HeadContext): SeoVillage | null {
	const layout = ctx.matches.find((m) => m.routeId === SITE_LAYOUT_ID);
	return (
		field<SeoVillage | null>(layout?.loaderData ?? ctx.loaderData, "village") ??
		null
	);
}

// The layout loaded and found no Village: the site is not set up yet (503).
function unprepared(ctx: HeadContext): boolean {
	const layout = ctx.matches.find((m) => m.routeId === SITE_LAYOUT_ID);
	return (
		layout?.loaderData !== undefined &&
		field(layout.loaderData, "village") === null
	);
}

export function seoHead(ctx: HeadContext) {
	if (unprepared(ctx)) return unpreparedHead();
	const village = villageOf(ctx);
	if (ctx.match?.status === "notFound") return notFoundHead(village);
	return buildHead(field<Seo>(ctx.loaderData, "seo"), village, siteOrigin());
}

export type SiteSearch = Partial<Record<CachedSearchKey, string>>;

// The search page also reads the words; the HTML cache bypasses it.
export type SearchPageSearch = SiteSearch & { q?: string };

// validateSearch for every cached public route: the page's own string
// parameters only, so tracking parameters never reach loaders or canonical
// URLs, and every parameter that reaches loaderDeps is in the cache key.
export function siteSearch(search: Record<string, unknown>): SiteSearch {
	const out: SiteSearch = {};
	for (const key of CACHED_SEARCH_KEYS) {
		const value = search[key];
		if (typeof value === "string") out[key] = value;
	}
	return out;
}

// loaderDeps picks again: router-core hands it the raw search merged with
// the validated one, so returning `search` would put tracking parameters
// into the loader deps and the match id the HTML cache key leaves out.
export function siteSearchDeps({ search }: { search: SiteSearch }): SiteSearch {
	return siteSearch(search);
}

// validateSearch and loaderDeps for /cari: the cached routes' parameters and
// the words.
export function searchPageSearch(
	search: Record<string, unknown>,
): SearchPageSearch {
	const out: SearchPageSearch = siteSearch(search);
	if (typeof search.q === "string") out.q = search.q;
	return out;
}

export function searchPageDeps({
	search,
}: {
	search: SearchPageSearch;
}): SearchPageSearch {
	return searchPageSearch(search);
}
