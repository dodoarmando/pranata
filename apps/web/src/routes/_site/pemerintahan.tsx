import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicGovernment, getPublicWelcome } from "@/api/public/client";
import type { PublicHolder } from "@/api/public/model";
import { HeadWelcome } from "@/components/site/head-welcome";
import { HomeSection } from "@/components/site/home/section";
import { KIND_MARKS, OfficialCard } from "@/components/site/official-card";
import { PageHero } from "@/components/site/page-hero";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { period } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";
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
				tab="/pemerintahan"
			/>
			{welcome ? (
				<HomeSection id="sambutan-judul" title="Sambutan Kepala Desa">
					<HeadWelcome welcome={welcome} zone={zone} />
				</HomeSection>
			) : null}
			{holders.length ? (
				<HomeSection
					id="perangkat-judul"
					anchor="perangkat"
					title="Perangkat desa yang menjabat"
					className="is-marble"
				>
					<ul className="site-people">
						{keyed(holders, (holder) => holder.title).map(({ key, item }) => (
							<OfficialCard key={key} holder={item} />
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
						{keyed(past, (head) => head.starts_on).map(
							({ key, item: head }) => (
								<li key={key}>
									<strong>
										{KIND_MARKS[head.kind] ? `${KIND_MARKS[head.kind]} ` : null}
										{head.name}
									</strong>
									<span>{period(head.starts_on, head.ends_on)}</span>
								</li>
							),
						)}
					</ul>
				</HomeSection>
			) : null}
			{bodies.length ? (
				<HomeSection
					id="lembaga-judul"
					anchor="lembaga"
					title="Lembaga desa"
					className={past.length ? "is-ruled" : undefined}
				>
					<ul className="site-bodies">
						{keyed(bodies, (body) => body.name).map(({ key, item: body }) => (
							<li key={key}>
								<h3>
									{body.name}
									{body.abbreviation ? ` (${body.abbreviation})` : null}
								</h3>
								{body.description ? <p>{body.description}</p> : null}
								{body.members.length ? (
									<ul className="site-members">
										{keyed(
											body.members,
											(member) => `${member.name}-${member.role}`,
										).map(({ key: memberKey, item: member }) => (
											<li key={memberKey}>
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
				<div className="site-wrap site-sec">
					<p className="site-empty">Data pemerintahan belum tersedia.</p>
				</div>
			) : null}
		</>
	);
}
