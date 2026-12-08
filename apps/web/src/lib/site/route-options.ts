import { siteOrigin } from "./origin";
import { buildHead, notFoundHead, type Seo, type SeoVillage } from "./seo";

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

// The Village comes from the `/_site` layout's loader; until that layout
// exists, from the route's own loader data.
function villageOf(ctx: HeadContext): SeoVillage | null {
	const layout = ctx.matches.find((m) => m.routeId === "/_site");
	return (
		field<SeoVillage | null>(layout?.loaderData ?? ctx.loaderData, "village") ??
		null
	);
}

export function seoHead(ctx: HeadContext) {
	const village = villageOf(ctx);
	if (ctx.match?.status === "notFound") return notFoundHead(village);
	return buildHead(field<Seo>(ctx.loaderData, "seo"), village, siteOrigin());
}

const SEARCH_KEYS = [
	"halaman",
	"kategori",
	"waktu",
	"jenis",
	"tahun",
	"q",
] as const;

export type SiteSearch = Partial<Record<(typeof SEARCH_KEYS)[number], string>>;

// validateSearch for every public route: the page's own string parameters
// only, so tracking parameters never reach loaders or canonical URLs.
export function siteSearch(search: Record<string, unknown>): SiteSearch {
	const out: SiteSearch = {};
	for (const key of SEARCH_KEYS) {
		const value = search[key];
		if (typeof value === "string") out[key] = value;
	}
	return out;
}

export function siteSearchDeps({ search }: { search: SiteSearch }): SiteSearch {
	return search;
}
