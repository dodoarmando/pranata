import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicCategories, listPublicEvents } from "@/api/public/client";
import { type Chip, Chips } from "@/components/site/chips";
import { IconClock } from "@/components/site/icons/clock";
import { IconPin } from "@/components/site/icons/pin";
import { PageHero } from "@/components/site/page-hero";
import { Pagination } from "@/components/site/pagination";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { clock, dayBlock } from "@/lib/site/format";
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
const LEAD = "Jadwal kegiatan pemerintah desa. Warga dipersilakan hadir.";

// One page of upcoming or past Events and the Categories for the filter
// chips. An unknown Category shows nothing (the API would answer 422 for
// it). Server only (D-08).
const loadEvents = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, search: SiteSearch) => {
		const page = pageParam(search.halaman);
		const past = search.waktu === "lalu";
		const categories = (await optional(getPublicCategories())) ?? [];
		const category = search.kategori;
		const known = !category || categories.some((c) => c.id === category);
		const events = known
			? await optional(
					listPublicEvents({
						when: past ? "past" : "upcoming",
						page: String(page),
						category,
					}),
				)
			: null;
		const query: Record<string, string> = {};
		if (past) query.waktu = "lalu";
		if (page > 1) query.halaman = String(page);
		if (category) query.kategori = category;
		const seo: Seo = {
			title: "Agenda kegiatan",
			description: LEAD,
			path: "/agenda",
			query,
		};
		return {
			seo,
			page,
			past,
			category: category ?? "",
			categories,
			items: events?.items ?? [],
			total: events?.total ?? 0,
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/agenda/")({
	validateSearch: siteSearch,
	loaderDeps: siteSearchDeps,
	loader: (ctx) => loadEvents(ctx, ctx.deps),
	head: seoHead,
	component: Agenda,
});

function Agenda() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { seo, page, past, category, categories, items, total } =
		Route.useLoaderData();
	if (!village) return null;

	const href = (waktu: boolean, kategori?: string) => {
		const params = new URLSearchParams();
		if (waktu) params.set("waktu", "lalu");
		if (kategori) params.set("kategori", kategori);
		const query = params.toString();
		return query ? `/agenda?${query}` : "/agenda";
	};
	const tabs: Chip[] = [
		{ key: "baru", label: "Akan datang", href: href(false, category) },
		{ key: "lalu", label: "Telah lewat", href: href(true, category) },
	];
	const chips: Chip[] = [
		{ key: "", label: "Semua", href: href(past) },
		...categories.map((c) => ({
			key: c.id,
			label: c.name,
			href: href(past, c.id),
		})),
	];
	const pastEnd = items.length === 0 && page > 1 && total > 0;

	return (
		<>
			<PageHero
				title="Agenda kegiatan"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Agenda" }]}
				lead={LEAD}
			/>
			<section className="site-sec" aria-label="Daftar agenda">
				<div className="site-wrap">
					<div className="site-bar-tools">
						<Chips
							label="Saring waktu"
							items={tabs}
							current={past ? "lalu" : "baru"}
						/>
						{categories.length ? (
							<Chips label="Saring kategori" items={chips} current={category} />
						) : null}
					</div>
					{items.length ? (
						<ul className="site-agenda">
							{items.map((event) => {
								const date = dayBlock(event.starts_at, village.time_zone);
								return (
									<li key={event.slug}>
										<a
											href={`/agenda/${event.slug}`}
											className={`site-agenda-row${event.cancelled ? " is-cancelled" : ""}`}
										>
											<time className="site-cal" dateTime={event.starts_at}>
												<b>{date.day}</b>
												<span>{date.month}</span>
											</time>
											<div>
												<p className="site-agenda-tags">
													<span className="site-tag">
														{event.category.name}
													</span>
													{event.cancelled ? (
														<span className="home-badge">Dibatalkan</span>
													) : null}
												</p>
												<h2>{event.title}</h2>
												<p className="site-metas">
													<span>
														<IconClock />
														{clock(event.starts_at, village.time_zone)}
													</span>
													<span>
														<IconPin />
														{event.location}
													</span>
												</p>
											</div>
										</a>
									</li>
								);
							})}
						</ul>
					) : pastEnd ? (
						<div className="site-empty">
							<p>Tidak ada agenda di halaman ini.</p>
							<a
								href={href(past, category)}
								className="site-btn site-btn-outline"
							>
								Ke halaman pertama
							</a>
						</div>
					) : (
						<p className="site-empty">
							{past
								? "Belum ada agenda yang telah lewat."
								: "Belum ada agenda yang akan datang."}
						</p>
					)}
					<Pagination
						current={page}
						total={total}
						perPage={PER_PAGE}
						path={seo.path}
						query={seo.query}
						label="Halaman agenda"
					/>
				</div>
			</section>
		</>
	);
}
