import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicGovernment, getPublicWelcome } from "@/api/public/client";
import type { PublicHolder, TenureKind } from "@/api/public/model";
import { HeadWelcome, initials } from "@/components/site/head-welcome";
import { HomeSection } from "@/components/site/home/section";
import { MediaImage } from "@/components/site/media-image";
import { PageHero } from "@/components/site/page-hero";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { period } from "@/lib/site/format";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const LEAD =
	"Kepala desa, perangkat desa yang sedang menjabat, dan lembaga desa yang bermitra dengan pemerintah desa.";
const SEO: Seo = {
	title: "Pemerintahan desa",
	description: LEAD,
	path: "/pemerintahan",
};

// "Pj." and "Plt." mark an appointee and an acting holder; a definitive
// Tenure has no mark.
const KIND_MARKS: Record<TenureKind, string | null> = {
	definitive: null,
	appointee: "Pj.",
	acting: "Plt.",
};

// The government and the Head's Welcome. Server only (D-08).
const loadGovernment = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => {
		const [government, welcome] = await Promise.all([
			optional(getPublicGovernment()),
			optional(getPublicWelcome()),
		]);
		return { seo: SEO, government, welcome };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/pemerintahan")({
	loader: (ctx) => loadGovernment(ctx),
	head: seoHead,
	component: Government,
});

// A card of the village head or of an official; a vacant Position reads
// "Belum terisi".
function OfficialCard({ holder }: Readonly<{ holder: PublicHolder }>) {
	const { official, title, kind } = holder;
	const mark = kind ? KIND_MARKS[kind] : null;
	return (
		<li className="home-card">
			{official?.photo ? (
				<MediaImage media={official.photo} sizes="3.5rem" />
			) : (
				<span aria-hidden="true">
					{official ? initials(official.name) : "—"}
				</span>
			)}
			<div>
				<strong>{official ? official.name : "Belum terisi"}</strong>
				{title}
			</div>
			{mark ? <small className="site-mark-tag">{mark}</small> : null}
		</li>
	);
}

function Government() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { government, welcome } = Route.useLoaderData();
	if (!village) return null;
	const zone = village.time_zone;
	const holders = government
		? [government.head, ...government.officials].filter(
				(holder): holder is PublicHolder => Boolean(holder),
			)
		: [];
	const past = government?.past_village_heads ?? [];
	const bodies = government?.institutions ?? [];

	return (
		<>
			<PageHero
				title="Pemerintahan desa"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Pemerintahan" }]}
				lead={LEAD}
			/>
			{welcome ? (
				<HomeSection
					id="sambutan-judul"
					title="Sambutan Kepala Desa"
					hiddenTitle
				>
					<HeadWelcome welcome={welcome} zone={zone} />
				</HomeSection>
			) : null}
			{holders.length ? (
				<HomeSection
					id="perangkat-judul"
					anchor="perangkat"
					title="Perangkat desa yang menjabat"
				>
					<ul className="home-people site-officials">
						{holders.map((holder) => (
							<OfficialCard key={holder.title} holder={holder} />
						))}
					</ul>
				</HomeSection>
			) : null}
			{past.length ? (
				<HomeSection
					id="terdahulu-judul"
					anchor="kepala-desa-terdahulu"
					title="Kepala desa dari masa ke masa"
				>
					<ul className="site-heads">
						{past.map((head) => (
							<li key={head.starts_on} className="home-card">
								<strong>
									{KIND_MARKS[head.kind] ? `${KIND_MARKS[head.kind]} ` : null}
									{head.name}
								</strong>
								<span>{period(head.starts_on, head.ends_on)}</span>
							</li>
						))}
					</ul>
				</HomeSection>
			) : null}
			{bodies.length ? (
				<HomeSection id="lembaga-judul" anchor="lembaga" title="Lembaga desa">
					<ul className="site-bodies">
						{bodies.map((body) => (
							<li key={body.name} className="home-card">
								<h3>
									{body.name}
									{body.abbreviation ? ` (${body.abbreviation})` : null}
								</h3>
								{body.description ? <p>{body.description}</p> : null}
								{body.members.length ? (
									<ul className="site-members">
										{body.members.map((member) => (
											<li key={`${member.name}-${member.role}`}>
												{member.name}
												<span>{member.role}</span>
											</li>
										))}
									</ul>
								) : null}
							</li>
						))}
					</ul>
				</HomeSection>
			) : null}
			{!welcome && !holders.length && !bodies.length ? (
				<p className="site-wrap site-empty">
					Data pemerintahan belum tersedia.
				</p>
			) : null}
		</>
	);
}
