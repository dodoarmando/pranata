import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { listPublicDocuments } from "@/api/public/client";
import type { DocumentType } from "@/api/public/model";
import { type Chip, Chips } from "@/components/site/chips";
import { IconDownload } from "@/components/site/icons/download";
import { IconFile } from "@/components/site/icons/file";
import { IconSearch } from "@/components/site/icons/search";
import { PageHero } from "@/components/site/page-hero";
import { Pagination } from "@/components/site/pagination";
import { SiteButton, SiteInput } from "@/components/ui/site";
import { DOCUMENT_TYPE_LABELS } from "@/lib/document-types";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { yearParam } from "@/lib/site/filters";
import { fileSize } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";
import { optional } from "@/lib/site/optional";
import { pageParam } from "@/lib/site/pagination";
import {
	type SiteSearch,
	seoHead,
	siteSearch,
	siteSearchDeps,
} from "@/lib/site/route-options";
import { DOCUMENT_TYPE_SLUGS, fromSlug } from "@/lib/site/search-params";
import type { Seo } from "@/lib/site/seo";

const PER_PAGE = 20;
const LEAD =
	"Dokumen resmi pemerintah desa yang terbuka untuk warga: anggaran, laporan, perencanaan, dan peraturan desa.";

// One page of Published documents, filtered by type and year. A type slug that
// means nothing, or a year that is not four digits, is ignored; a year out of
// range lists nothing. Server only (D-08).
const loadDocuments = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, search: SiteSearch) => {
		const page = pageParam(search.halaman);
		const type = fromSlug(DOCUMENT_TYPE_SLUGS, search.jenis);
		const year = yearParam(search.tahun);
		const documents = await optional(
			listPublicDocuments({
				page,
				type,
				year: year ? Number(year) : undefined,
			}),
			[404, 422],
		);
		const query: Record<string, string> = {};
		if (page > 1) query.halaman = String(page);
		if (type) query.jenis = DOCUMENT_TYPE_SLUGS[type];
		if (year) query.tahun = year;
		const seo: Seo = {
			title: "Dokumen",
			description: LEAD,
			path: "/dokumen",
			query,
		};
		return {
			seo,
			page,
			type: type ?? null,
			year,
			items: documents?.items ?? [],
			total: documents?.total ?? 0,
			years: documents?.years ?? [],
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/dokumen")({
	validateSearch: siteSearch,
	loaderDeps: siteSearchDeps,
	loader: (ctx) => loadDocuments(ctx, ctx.deps),
	head: seoHead,
	component: Documents,
});

// A filter link keeps the other filter and drops the page.
function href(type: DocumentType | null, year: string): string {
	const params = new URLSearchParams();
	if (type) params.set("jenis", DOCUMENT_TYPE_SLUGS[type]);
	if (year) params.set("tahun", year);
	const query = params.toString();
	return query ? `/dokumen?${query}` : "/dokumen";
}

function Documents() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { seo, page, type, year, items, total, years } = Route.useLoaderData();
	if (!village) return null;

	const types = Object.keys(DOCUMENT_TYPE_LABELS) as DocumentType[];
	const typeChips: Chip[] = [
		{ key: "", label: "Semua jenis", href: href(null, year) },
		...types.map((t) => ({
			key: t,
			label: DOCUMENT_TYPE_LABELS[t],
			href: href(t, year),
		})),
	];
	const yearChips: Chip[] = [
		{ key: "", label: "Semua tahun", href: href(type, "") },
		...years.map((y) => ({
			key: String(y),
			label: String(y),
			href: href(type, String(y)),
		})),
	];

	return (
		<>
			<PageHero
				title="Dokumen"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Dokumen" }]}
				lead={LEAD}
			/>
			<section className="site-sec" aria-label="Daftar dokumen">
				<div className="site-wrap">
					<div className="site-bar-tools">
						<search>
							<form action="/cari" method="get" className="site-search">
								<SiteInput type="hidden" name="jenis" value="dokumen" />
								<label htmlFor="cari-dokumen" className="sr-only">
									Cari dokumen
								</label>
								<SiteInput
									id="cari-dokumen"
									type="search"
									name="q"
									placeholder="Cari judul dokumen…"
								/>
								<SiteButton type="submit">
									<IconSearch />
									Cari
								</SiteButton>
							</form>
						</search>
						<Chips
							label="Saring jenis dokumen"
							items={typeChips}
							current={type ?? ""}
						/>
						{/* A refused year lists no years, but "Semua tahun" stays. */}
						{years.length || year ? (
							<Chips label="Saring tahun" items={yearChips} current={year} />
						) : null}
					</div>
					{items.length ? (
						<ul className="home-rows site-rows">
							{keyed(items, (doc) => doc.file.url).map(({ key, item: doc }) => (
								<li key={key} className="home-card">
									<span className="home-icon">
										<IconFile />
									</span>
									<div>
										<h2>{doc.title}</h2>
										<p>
											{DOCUMENT_TYPE_LABELS[doc.document_type]} · Tahun{" "}
											{doc.fiscal_year} · {fileSize(doc.file.bytes)}
										</p>
									</div>
									<a
										href={doc.file.url}
										download={doc.file.name}
										aria-label={`Unduh ${doc.title}`}
										className="site-btn site-btn-outline"
									>
										<IconDownload />
										Unduh
									</a>
								</li>
							))}
						</ul>
					) : (
						<p className="site-empty">Belum ada dokumen.</p>
					)}
					<Pagination
						current={page}
						total={total}
						perPage={PER_PAGE}
						path={seo.path}
						query={seo.query}
						label="Halaman dokumen"
					/>
				</div>
			</section>
		</>
	);
}
