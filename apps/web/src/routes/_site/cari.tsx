import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { ApiError } from "@/api/fetcher";
import { searchPublic } from "@/api/public/client";
import type { SearchHit } from "@/api/public/model";
import { type Chip, Chips } from "@/components/site/chips";
import { IconSearch } from "@/components/site/icons/search";
import { PageHero } from "@/components/site/page-hero";
import { Pagination } from "@/components/site/pagination";
import { SiteButton, SiteInput } from "@/components/ui/site";
import { KIND_LABELS, SLUG_PREFIX } from "@/lib/content-labels";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { longDate } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";
import { pageParam } from "@/lib/site/pagination";
import {
	type SearchPageSearch,
	searchPageDeps,
	searchPageSearch,
	seoHead,
} from "@/lib/site/route-options";
import {
	fromSlug,
	SEARCH_KIND_SLUGS,
	searchQuery,
} from "@/lib/site/search-params";
import type { Seo } from "@/lib/site/seo";

const PER_PAGE = 10;

// The hits of one query. Under two characters there is no API call. The
// words are cut and trimmed first, so the API takes them; should it still
// refuse them (422), the page shows no hits instead of an error. Server only
// (D-08). The HTML cache bypasses this route (Task 3).
const loadSearch = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, search: SearchPageSearch) => {
		const { q, tooShort } = searchQuery(search.q);
		const page = pageParam(search.halaman);
		const kind = fromSlug(SEARCH_KIND_SLUGS, search.jenis);
		let hits: { items: SearchHit[]; total: number } = { items: [], total: 0 };
		if (!tooShort) {
			try {
				hits = await searchPublic({ q, kind, page });
			} catch (error) {
				if (!(error instanceof ApiError && error.status === 422)) throw error;
			}
		}
		const seo: Seo = {
			title: "Hasil pencarian",
			description: null,
			path: "/cari",
			query: q ? { q } : {},
			noindex: true,
		};
		return {
			seo,
			q,
			tooShort,
			page,
			kind: kind ?? null,
			items: hits.items,
			total: hits.total,
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/cari")({
	validateSearch: searchPageSearch,
	loaderDeps: searchPageDeps,
	loader: (ctx) => loadSearch(ctx, ctx.deps),
	head: seoHead,
	component: SearchResults,
});

// A hit's address: the file for a document, else the detail page.
function hitHref(hit: SearchHit): string | null {
	if (hit.file_url) return hit.file_url;
	const prefix = SLUG_PREFIX[hit.kind];
	return hit.slug && prefix ? `/${prefix}/${hit.slug}` : null;
}

function SearchResults() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { q, tooShort, page, kind, items, total } = Route.useLoaderData();
	if (!village) return null;

	const kinds = Object.keys(
		SEARCH_KIND_SLUGS,
	) as (keyof typeof SEARCH_KIND_SLUGS)[];
	const chipHref = (slug?: string) => {
		const params = new URLSearchParams({ q });
		if (slug) params.set("jenis", slug);
		return `/cari?${params.toString()}`;
	};
	const chips: Chip[] = [
		{ key: "", label: "Semua", href: chipHref() },
		...kinds.map((k) => ({
			key: k,
			label: KIND_LABELS[k],
			href: chipHref(SEARCH_KIND_SLUGS[k]),
		})),
	];

	return (
		<>
			<PageHero
				title="Hasil pencarian"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Pencarian" }]}
			/>
			<section className="site-sec" aria-label="Hasil pencarian">
				<div className="site-wrap">
					<div className="site-bar-tools">
						<search>
							<form action="/cari" method="get" className="site-search">
								{kind ? (
									<SiteInput
										type="hidden"
										name="jenis"
										value={SEARCH_KIND_SLUGS[kind]}
									/>
								) : null}
								<label htmlFor="cari-q" className="sr-only">
									Kata yang dicari
								</label>
								<SiteInput
									id="cari-q"
									type="search"
									name="q"
									defaultValue={q}
									placeholder="Cari berita, agenda, dokumen…"
								/>
								<SiteButton type="submit">
									<IconSearch />
									Cari
								</SiteButton>
							</form>
						</search>
						{tooShort ? null : (
							<Chips label="Saring jenis" items={chips} current={kind ?? ""} />
						)}
					</div>
					{tooShort ? (
						<p className="site-empty">Ketik minimal 2 huruf.</p>
					) : items.length ? (
						<ul className="site-hits">
							{keyed(
								items,
								(hit) => `${hit.kind}${hit.slug ?? hit.file_url}`,
							).map(({ key, item: hit }) => {
								const to = hitHref(hit);
								const title = to ? <a href={to}>{hit.title}</a> : hit.title;
								return (
									<li key={key} className="home-card">
										<div>
											<p className="site-hit-kind">{KIND_LABELS[hit.kind]}</p>
											<h2>{title}</h2>
											<p>{hit.excerpt}</p>
											{hit.date ? (
												<small>{longDate(hit.date, village.time_zone)}</small>
											) : null}
										</div>
									</li>
								);
							})}
						</ul>
					) : (
						<p className="site-empty">Tidak ada hasil untuk “{q}”.</p>
					)}
					<Pagination
						current={page}
						total={total}
						perPage={PER_PAGE}
						path="/cari"
						query={kind ? { q, jenis: SEARCH_KIND_SLUGS[kind] } : { q }}
						label="Halaman hasil"
					/>
				</div>
			</section>
		</>
	);
}
