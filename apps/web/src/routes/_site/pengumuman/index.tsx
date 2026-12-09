import { createFileRoute } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { listPublicAnnouncements } from "@/api/public/client";
import { IconCalendar } from "@/components/site/icons/calendar";
import { PageHero } from "@/components/site/page-hero";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { period } from "@/lib/site/format";
import { optional } from "@/lib/site/optional";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

const SEO: Seo = {
	title: "Pengumuman",
	description: "Informasi penting dari pemerintah desa yang sedang berlaku.",
	path: "/pengumuman",
};

// The Announcements in effect. Server only (D-08).
const loadAnnouncements = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget) => ({
		seo: SEO,
		items: (await optional(listPublicAnnouncements())) ?? [],
	}))
	.client(loadDocument);

export const Route = createFileRoute("/_site/pengumuman/")({
	loader: (ctx) => loadAnnouncements(ctx),
	head: seoHead,
	component: Announcements,
});

function Announcements() {
	const { items } = Route.useLoaderData();
	return (
		<>
			<PageHero
				title="Pengumuman"
				crumbs={[{ label: "Beranda", to: "/" }, { label: "Pengumuman" }]}
				lead="Informasi penting dari pemerintah desa. Pengumuman tampil hanya selama masa berlakunya."
			/>
			<section className="site-sec" aria-label="Daftar pengumuman">
				<div className="site-wrap">
					{items.length ? (
						<ul className="site-notices">
							{items.map((item) => (
								<li key={item.slug}>
									<a href={`/pengumuman/${item.slug}`} className="site-notice">
										<span className="site-notice-period">
											<IconCalendar />
											Berlaku {period(item.starts_on, item.ends_on)}
										</span>
										<h2>{item.title}</h2>
										<p>{item.excerpt}</p>
									</a>
								</li>
							))}
						</ul>
					) : (
						<p className="site-empty">
							Tidak ada pengumuman yang sedang berlaku.
						</p>
					)}
				</div>
			</section>
		</>
	);
}
