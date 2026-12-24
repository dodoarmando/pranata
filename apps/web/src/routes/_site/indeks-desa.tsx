import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicIndeksDesa } from "@/api/public/client";
import { EditionCard } from "@/components/site/edition";
import { PageHero } from "@/components/site/page-hero";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const LEAD =
	"Status dan skor perkembangan desa dari kementerian. Sebelum 2024 skor memakai Indeks Desa Membangun (IDM) dengan skala 0–1.";
const SEO: Seo = {
	title: "Indeks Desa",
	description: LEAD,
	path: "/indeks-desa",
};

// Every Edition, newest first. Server only (D-08).
const loadEditions = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		const editions = await optional(getPublicIndeksDesa());
		return { seo: SEO, editions: editions ?? [] };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/indeks-desa")({
	loader: (ctx) => loadEditions(ctx),
	head: seoHead,
	component: IndeksDesa,
});

function IndeksDesa() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { editions } = Route.useLoaderData();
	if (!village) return null;

	return (
		<>
			<PageHero
				title="Indeks Desa"
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Data Desa" },
					{ label: "Indeks Desa" },
				]}
				lead={LEAD}
				tab="/indeks-desa"
			/>
			<section className="site-sec" aria-label="Riwayat Indeks Desa">
				<div className="site-wrap">
					{editions.length ? (
						<ul className="site-editions">
							{editions.map((edition) => (
								<li key={`${edition.scale}-${edition.year}`}>
									<EditionCard edition={edition} level={2} />
								</li>
							))}
						</ul>
					) : (
						<p className="site-empty">Belum ada data Indeks Desa.</p>
					)}
				</div>
			</section>
		</>
	);
}
