import { createFileRoute } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicAnnouncement } from "@/api/public/client";
import { IconCalendar } from "@/components/site/icons/calendar";
import { NotFound } from "@/components/site/not-found";
import { PageHero } from "@/components/site/page-hero";
import { RichText } from "@/components/site/rich-text";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { period } from "@/lib/site/format";
import { loadDetail } from "@/lib/site/load-detail";
import { seoHead } from "@/lib/site/route-options";
import { type Seo, textFromHtml } from "@/lib/site/seo";

// The Announcement in effect, or a 301 for an old Slug (D-25) or a 404.
// Server only (D-08).
const loadAnnouncement = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, slug: string) => {
		const item = await loadDetail(
			() => getPublicAnnouncement(slug),
			"/pengumuman/$slug",
		);
		const seo: Seo = {
			title: item.title,
			description: textFromHtml(item.html),
			path: `/pengumuman/${item.slug}`,
		};
		return { seo, item };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/pengumuman/$slug")({
	// The loader, the page and its 404 share one chunk: no separate preload.
	codeSplitGroupings: [["loader", "component", "notFoundComponent"]],
	loader: (ctx) => loadAnnouncement(ctx, ctx.params.slug),
	head: seoHead,
	component: Announcement,
	notFoundComponent: NotFound,
});

function Announcement() {
	const { item } = Route.useLoaderData();
	return (
		<>
			<PageHero
				title={item.title}
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Pengumuman", to: "/pengumuman" },
					{ label: item.title },
				]}
			/>
			<div className="site-wrap site-article">
				<article>
					<p className="site-meta">
						<span>
							<IconCalendar />
							Berlaku {period(item.starts_on, item.ends_on)}
						</span>
					</p>
					<RichText html={item.html} />
				</article>
			</div>
		</>
	);
}
