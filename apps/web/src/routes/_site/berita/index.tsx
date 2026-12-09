import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicCategories, listPublicNews } from "@/api/public/client";
import { type Chip, Chips } from "@/components/site/chips";
import { IconSearch } from "@/components/site/icons/search";
import { NewsCard } from "@/components/site/news-card";
import { PageHero } from "@/components/site/page-hero";
import { Pagination } from "@/components/site/pagination";
import { SiteButton, SiteInput } from "@/components/ui/site";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { optional } from "@/lib/site/optional";
import { pageParam } from "@/lib/site/pagination";
import {
	type SiteSearch,
	seoHead,
	siteSearch,
	siteSearchDeps,
} from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const PER_PAGE = 9;

// One page of News Posts and the Categories for the filter chips. An unknown
// Category shows nothing (the API would answer 422 for it). Server only
// (D-08): neither the API client nor this logic ships to the browser.
const loadNews = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, search: SiteSearch) => {
		const page = pageParam(search.halaman);
		const categories = (await optional(getPublicCategories())) ?? [];
		const category = search.kategori;
		const known = !category || categories.some((c) => c.id === category);
		const news = known
			? await optional(listPublicNews({ page: String(page), category }))
			: null;
		const query: Record<string, string> = {};
		if (page > 1) query.halaman = String(page);
		if (category) query.kategori = category;
		const seo: Seo = {
			title: "Berita desa",
			description:
				"Kabar kegiatan, pembangunan, dan keputusan pemerintah desa.",
			path: "/berita",
			query,
		};
		return {
			seo,
			page,
			category: category ?? "",
			categories,
			items: news?.items ?? [],
			total: news?.total ?? 0,
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/berita/")({
	validateSearch: siteSearch,
	loaderDeps: siteSearchDeps,
	loader: (ctx) => loadNews(ctx, ctx.deps),
	head: seoHead,
	component: NewsList,
});

const chipHref = (id?: string) => (id ? `/berita?kategori=${id}` : "/berita");

function NewsList() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { seo, page, category, categories, items, total } =
		Route.useLoaderData();
	if (!village) return null;

	const chips: Chip[] = [
		{ key: "", label: "Semua", href: chipHref() },
		...categories.map((c) => ({
			key: c.id,
			label: c.name,
			href: chipHref(c.id),
		})),
	];
	const pastEnd = items.length === 0 && page > 1 && total > 0;

	return (
		<>
			<PageHero
				title="Berita desa"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Berita" }]}
				lead="Kabar kegiatan, pembangunan, dan keputusan pemerintah desa."
			/>
			<section className="site-sec" aria-label="Daftar berita">
				<div className="site-wrap">
					<div className="site-bar-tools">
						<search>
							<form action="/cari" method="get" className="site-search">
								<SiteInput type="hidden" name="jenis" value="berita" />
								<label htmlFor="cari-berita" className="sr-only">
									Cari berita
								</label>
								<SiteInput
									id="cari-berita"
									type="search"
									name="q"
									placeholder="Cari judul berita…"
								/>
								<SiteButton type="submit">
									<IconSearch />
									Cari
								</SiteButton>
							</form>
						</search>
						{categories.length ? (
							<Chips label="Saring kategori" items={chips} current={category} />
						) : null}
					</div>
					{items.length ? (
						<ul className="site-news-list">
							{items.map((post) => (
								<li key={post.slug}>
									<NewsCard
										post={post}
										zone={village.time_zone}
										sizes="(min-width: 48rem) 20rem, 100vw"
										excerpt
									/>
								</li>
							))}
						</ul>
					) : pastEnd ? (
						<div className="site-empty">
							<p>Tidak ada berita di halaman ini.</p>
							<a
								href={category ? chipHref(category) : "/berita"}
								className="site-btn site-btn-outline"
							>
								Ke halaman pertama
							</a>
						</div>
					) : (
						<p className="site-empty">Belum ada berita.</p>
					)}
					<Pagination
						current={page}
						total={total}
						perPage={PER_PAGE}
						path={seo.path}
						query={seo.query}
						label="Halaman berita"
					/>
				</div>
			</section>
		</>
	);
}
