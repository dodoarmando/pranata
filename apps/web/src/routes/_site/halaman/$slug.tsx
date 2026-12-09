import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { useMemo } from "react";
import { getPublicPage } from "@/api/public/client";
import { NotFound } from "@/components/site/not-found";
import { PageHero } from "@/components/site/page-hero";
import { RichText } from "@/components/site/rich-text";
import { SideNav } from "@/components/site/side-nav";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { longDate } from "@/lib/site/format";
import { loadDetail } from "@/lib/site/load-detail";
import { buildMenu, pageGroup } from "@/lib/site/menu";
import { seoHead } from "@/lib/site/route-options";
import { type Seo, textFromHtml } from "@/lib/site/seo";

// The Page, or a 301 for an old Slug (D-25) or a 404. Server only (D-08).
const loadPage = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, slug: string) => {
		const page = await loadDetail(() => getPublicPage(slug), "/halaman/$slug");
		const seo: Seo = {
			title: page.title,
			description: textFromHtml(page.html),
			path: `/halaman/${page.slug}`,
		};
		return { seo, page };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/halaman/$slug")({
	// The loader, the page and its 404 share one chunk: no separate preload.
	codeSplitGroupings: [["loader", "component", "notFoundComponent"]],
	loader: (ctx) => loadPage(ctx, ctx.params.slug),
	head: seoHead,
	component: PagePage,
	notFoundComponent: NotFound,
});

function PagePage() {
	const { village, menuPages } = useLoaderData({ from: "/_site" });
	const { page } = Route.useLoaderData();
	const group = useMemo(
		() => pageGroup(buildMenu(menuPages), page.slug),
		[menuPages, page.slug],
	);
	if (!village) return null;

	return (
		<>
			<PageHero
				title={page.title}
				crumbs={[
					{ label: "Beranda", to: "/" },
					...(group ? [{ label: group.label }] : []),
					{ label: page.title },
				]}
			/>
			<div className="site-wrap site-side-layout">
				<article className="site-sec">
					<RichText html={page.html} />
					<p className="site-sub">
						Terakhir diperbarui {longDate(page.updated_at, village.time_zone)}.
					</p>
				</article>
				{group ? (
					<SideNav group={group} current={`/halaman/${page.slug}`} />
				) : null}
			</div>
		</>
	);
}
