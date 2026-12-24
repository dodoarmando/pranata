import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicVillageMap } from "@/api/public/client";
import { HomeSection } from "@/components/site/home/section";
import { LazyVillageMap } from "@/components/site/lazy-village-map";
import { PageHero } from "@/components/site/page-hero";
import { MapWithBorders, RegionFacts } from "@/components/site/region-facts";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const LEAD = "Luas, batas dan peta wilayah desa.";
const SEO: Seo = {
	title: "Wilayah & Peta",
	description: LEAD,
	path: "/wilayah",
};

// The region's facts, Hamlets and Landmarks. Without the boundary: it can be
// megabytes of GeoJSON, and the map fetches it itself when it activates.
// Server only (D-08).
const loadRegion = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		const map = await optional(getPublicVillageMap({ boundary: "false" }));
		return { seo: SEO, map };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/wilayah")({
	loader: (ctx) => loadRegion(ctx),
	head: seoHead,
	component: Region,
});

function Region() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { map } = Route.useLoaderData();
	if (!village) return null;
	const hasRw = village.settings.region_has_rw;

	return (
		<>
			<PageHero
				title="Wilayah & Peta"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Wilayah & Peta" }]}
				lead={LEAD}
				tab="/wilayah"
			/>
			{map ? (
				<>
					<HomeSection
						id="fakta-judul"
						anchor="fakta"
						title="Peta dan fakta wilayah"
						wide
					>
						<div className="site-region">
							<MapWithBorders map={map}>
								<LazyVillageMap
									map={map}
									label={`Peta wilayah Desa ${village.name}`}
									tapOnly
								/>
							</MapWithBorders>
							<RegionFacts map={map} hasRw={hasRw} withCoordinates />
						</div>
					</HomeSection>
					{map.region.hamlet_list.length ? (
						<HomeSection
							id="dusun-judul"
							anchor="dusun"
							title={`Daftar ${map.region.hamlet_term}`}
							note={
								hasRw
									? `${map.region.rws} RW dan ${map.region.rts} RT`
									: `${map.region.rts} RT`
							}
							className="is-tint"
						>
							<ul className="site-hamlets">
								{map.region.hamlet_list.map((hamlet) => (
									<li key={hamlet.name}>
										<h3>
											{map.region.hamlet_term} {hamlet.name}
										</h3>
										{hamlet.head ? (
											<p>
												Kepala {map.region.hamlet_term.toLowerCase()}:{" "}
												{hamlet.head}
											</p>
										) : (
											<p>
												Kepala {map.region.hamlet_term.toLowerCase()} belum
												tercatat
											</p>
										)}
									</li>
								))}
							</ul>
						</HomeSection>
					) : null}
				</>
			) : (
				<div className="site-wrap site-sec">
					<p className="site-empty">Data wilayah belum tersedia.</p>
				</div>
			)}
		</>
	);
}
