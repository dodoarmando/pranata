import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { useEffect, useRef } from "react";
import { ApiError } from "@/api/fetcher";
import {
	getPublicContacts,
	getPublicGovernment,
	searchPublic,
} from "@/api/public/client";
import type { SearchHit } from "@/api/public/model";
import { type Chip, Chips } from "@/components/site/chips";
import { ContactRow } from "@/components/site/contact-row";
import { IconSearch } from "@/components/site/icons/search";
import { PageHero } from "@/components/site/page-hero";
import { Pagination } from "@/components/site/pagination";
import { SiteButton, SiteInput } from "@/components/ui/site";
import { KIND_LABELS, SLUG_PREFIX } from "@/lib/content-labels";
import {
	type DirectoryHits,
	searchDirectory,
	withoutTitle,
} from "@/lib/site/directory-search";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { longDate } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";
import { optional } from "@/lib/site/optional";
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
		// People and numbers stand above the first page of everything.
		let directory: DirectoryHits = { contacts: [], people: [] };
		if (!tooShort && !kind && page === 1) {
			const [groups, government] = await Promise.all([
				optional(getPublicContacts()),
				optional(getPublicGovernment()),
			]);
			directory = searchDirectory(q, groups ?? [], government);
		}
		const seo: Seo = {
			title: q ? "Hasil pencarian" : "Pencarian",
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
			directory,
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

// Where to go on from a search that found nothing.
const NEXT = [
	["/kontak", "Kontak penting"],
	["/berita", "Berita"],
	["/pengumuman", "Pengumuman"],
	["/agenda", "Agenda"],
	["/dokumen", "Dokumen"],
] as const;

// The numbers to call and the officials that answer the query.
function Directory({ hits }: Readonly<{ hits: DirectoryHits }>) {
	return (
		<section className="site-directory" aria-labelledby="langsung-judul">
			<h2 id="langsung-judul">Kontak dan perangkat desa</h2>
			<ul className="site-list">
				{keyed(hits.contacts, (contact) => contact.name + contact.tel).map(
					({ key, item }) => (
						<ContactRow key={key} contact={item} note={item.description} />
					),
				)}
				{keyed(hits.people, (person) => person.name + person.title).map(
					({ key, item }) => (
						<li key={key} className="site-row">
							<div>
								<h3>{item.name}</h3>
								<p>{item.title}</p>
							</div>
							<a href="/pemerintahan" className="site-more">
								Pemerintahan desa
							</a>
						</li>
					),
				)}
			</ul>
		</section>
	);
}

function SearchResults() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { q, tooShort, page, kind, items, total, directory } =
		Route.useLoaderData();
	const input = useRef<HTMLInputElement>(null);
	// Whoever comes through the magnifying glass has nothing to read yet.
	useEffect(() => {
		if (!q) input.current?.focus();
	}, [q]);
	if (!village) return null;

	const found = directory.contacts.length + directory.people.length > 0;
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
				title={q ? "Hasil pencarian" : "Pencarian"}
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Pencarian" }]}
			/>
			<section className="site-sec" aria-label="Hasil pencarian">
				<div className="site-wrap">
					<div className="site-tools">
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
									ref={input}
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
					{found ? <Directory hits={directory} /> : null}
					{tooShort ? (
						<p className="site-empty">
							Tulis apa yang Anda cari, minimal 2 huruf: berita, agenda,
							dokumen, nama perangkat desa, atau nomor penting.
						</p>
					) : items.length ? (
						<ul className="site-hits">
							{keyed(
								items,
								(hit) => `${hit.kind}${hit.slug ?? hit.file_url}`,
							).map(({ key, item: hit }) => {
								const to = hitHref(hit);
								const title = to ? <a href={to}>{hit.title}</a> : hit.title;
								return (
									<li key={key}>
										<h2>{title}</h2>
										<p>{withoutTitle(hit.excerpt, hit.title)}</p>
										<p className="site-tag">
											{KIND_LABELS[hit.kind]}
											{hit.date
												? `, ${longDate(hit.date, village.time_zone)}`
												: null}
										</p>
									</li>
								);
							})}
						</ul>
					) : (
						<div className="site-empty">
							<p>
								{found
									? `Tidak ada berita, agenda, atau dokumen tentang “${q}”.`
									: `Tidak ada hasil untuk “${q}”.`}
							</p>
							{found ? null : (
								<>
									<p>Coba kata yang lebih umum, atau lihat langsung:</p>
									<ul className="site-next">
										{NEXT.map(([to, label]) => (
											<li key={to}>
												<a href={to} className="site-btn site-btn-outline">
													{label}
												</a>
											</li>
										))}
									</ul>
								</>
							)}
						</div>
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
