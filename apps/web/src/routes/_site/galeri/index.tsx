import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { listPublicAlbums } from "@/api/public/client";
import { IconImage } from "@/components/site/icons/image";
import { MediaImage } from "@/components/site/media-image";
import { PageHero } from "@/components/site/page-hero";
import { Pagination } from "@/components/site/pagination";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { longDate } from "@/lib/site/format";
import { optional } from "@/lib/site/optional";
import { pageParam } from "@/lib/site/pagination";
import {
	type SiteSearch,
	seoHead,
	siteSearch,
	siteSearchDeps,
} from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const PER_PAGE = 12;
const LEAD = "Foto kegiatan dan pembangunan desa.";

// One page of Albums, newest first. Server only (D-08).
const loadAlbums = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, search: SiteSearch) => {
		const page = pageParam(search.halaman);
		const albums = await optional(listPublicAlbums({ page: String(page) }));
		const seo: Seo = {
			title: "Galeri",
			description: LEAD,
			path: "/galeri",
			query: page > 1 ? { halaman: String(page) } : {},
		};
		return {
			seo,
			page,
			items: albums?.items ?? [],
			total: albums?.total ?? 0,
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/galeri/")({
	validateSearch: siteSearch,
	loaderDeps: siteSearchDeps,
	loader: (ctx) => loadAlbums(ctx, ctx.deps),
	head: seoHead,
	component: Gallery,
});

function Gallery() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { seo, page, items, total } = Route.useLoaderData();
	if (!village) return null;
	const pastEnd = items.length === 0 && page > 1 && total > 0;

	return (
		<>
			<PageHero
				title="Galeri"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Galeri" }]}
				lead={LEAD}
			/>
			<section className="site-sec" aria-label="Daftar album">
				<div className="site-wrap">
					{items.length ? (
						<ul className="site-albums">
							{items.map((album) => (
								<li key={album.slug}>
									<a href={`/galeri/${album.slug}`} className="site-album">
										{album.cover ? (
											<MediaImage
												media={album.cover}
												sizes="(min-width: 64rem) 18rem, (min-width: 40rem) 33vw, 100vw"
											/>
										) : (
											<span className="site-album-empty" aria-hidden="true">
												<IconImage />
											</span>
										)}
										<h2>{album.title}</h2>
										<p>
											{album.photo_count} foto
											{album.held_on
												? ` · ${longDate(album.held_on, village.time_zone)}`
												: null}
										</p>
									</a>
								</li>
							))}
						</ul>
					) : pastEnd ? (
						<div className="site-empty">
							<p>Tidak ada album di halaman ini.</p>
							<a href="/galeri" className="site-btn site-btn-outline">
								Ke halaman pertama
							</a>
						</div>
					) : (
						<p className="site-empty">Belum ada album.</p>
					)}
					<Pagination
						current={page}
						total={total}
						perPage={PER_PAGE}
						path={seo.path}
						query={seo.query}
						label="Halaman album"
					/>
				</div>
			</section>
		</>
	);
}
