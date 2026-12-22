import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { useMemo } from "react";
import { getPublicIndeksDesa } from "@/api/public/client";
import { EditionCard } from "@/components/site/edition";
import { HomeSection } from "@/components/site/home/section";
import { PageHero } from "@/components/site/page-hero";
import { RichText } from "@/components/site/rich-text";
import { SideNav } from "@/components/site/side-nav";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { keyed } from "@/lib/site/keys";
import { buildMenu } from "@/lib/site/menu";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const SEO: Seo = {
	title: "Profil Desa",
	description: "Gambaran umum, visi dan misi, serta status Indeks Desa.",
	path: "/profil",
};

// The latest Edition; the Village itself comes from the layout. Server only
// (D-08).
const loadProfile = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		const editions = await optional(getPublicIndeksDesa());
		return { seo: SEO, edition: editions?.[0] ?? null };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/profil")({
	loader: (ctx) => loadProfile(ctx),
	head: seoHead,
	component: Profile,
});

function Profile() {
	const { village, menuPages } = useLoaderData({ from: "/_site" });
	const { edition } = Route.useLoaderData();
	const group = useMemo(
		() => buildMenu(menuPages).find((entry) => entry.label === "Profil"),
		[menuPages],
	);
	if (!village) return null;
	const { vision, missions, rpjmdes, overview_html: overview } = village;
	const hasPlan = Boolean(vision) || missions.length > 0;

	return (
		<>
			<PageHero
				title="Profil Desa"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Profil Desa" }]}
			/>
			<div className="site-wrap site-side-layout">
				<div className="site-sec">
					{overview ? (
						<RichText html={overview} />
					) : (
						<p className="site-empty">Gambaran umum desa belum tersedia.</p>
					)}
				</div>
				{group ? <SideNav group={group} current="/profil" /> : null}
			</div>
			{hasPlan ? (
				<HomeSection
					id="visi-misi-judul"
					anchor="visi-misi"
					title="Visi & Misi"
				>
					{rpjmdes ? (
						<p className="site-sub">
							RPJMDes {rpjmdes.start}–{rpjmdes.end}
						</p>
					) : null}
					<div className="site-vision">
						{vision ? (
							<blockquote className="home-card">
								<h3>Visi</h3>
								<p>{vision}</p>
							</blockquote>
						) : null}
						{missions.length ? (
							<div>
								<h3>Misi</h3>
								<ol className="site-missions">
									{keyed(missions, (text) => text).map(
										({ key, item: text }) => (
											<li key={key} className="home-card">
												{text}
											</li>
										),
									)}
								</ol>
							</div>
						) : null}
					</div>
				</HomeSection>
			) : null}
			{edition ? (
				<HomeSection
					id="indeks-desa-judul"
					anchor="indeks-desa"
					title="Indeks Desa"
					more={["/indeks-desa", "Riwayat Indeks Desa"]}
				>
					<EditionCard edition={edition} level={3} />
				</HomeSection>
			) : null}
		</>
	);
}
