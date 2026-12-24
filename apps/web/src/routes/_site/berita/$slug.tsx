import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicNews, listPublicNews } from "@/api/public/client";
import { MediaImage } from "@/components/site/media-image";
import { NewsCard } from "@/components/site/news-card";
import { NotFound } from "@/components/site/not-found";
import { PageHero } from "@/components/site/page-hero";
import { RichText } from "@/components/site/rich-text";
import { ShareLinks } from "@/components/site/share-links";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { longDate } from "@/lib/site/format";
import { loadDetail } from "@/lib/site/load-detail";
import { optional } from "@/lib/site/optional";
import { siteOrigin } from "@/lib/site/origin";
import { seoHead } from "@/lib/site/route-options";
import { type Seo, textFromHtml } from "@/lib/site/seo";
import { articleJsonLd } from "@/lib/site/structured-data";

// The News Post, or a 301 for an old Slug (D-25) or a 404, and three other
// posts. Server only (D-08). The Village's name comes from the layout.
const loadPost = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, slug: string, village: string) => {
		const post = await loadDetail(() => getPublicNews(slug), "/berita/$slug");
		const latest = await optional(listPublicNews({ page: "1" }));
		const path = `/berita/${post.slug}`;
		const url = `${siteOrigin()}${path}`;
		const seo: Seo = {
			title: post.title,
			description: textFromHtml(post.html),
			path,
			image: post.cover,
			type: "article",
			jsonLd: [articleJsonLd(post, url, village)],
		};
		return {
			seo,
			post,
			url,
			more: (latest?.items ?? [])
				.filter((item) => item.slug !== post.slug)
				.slice(0, 3),
		};
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/berita/$slug")({
	// The loader, the page and its 404 share one chunk: no separate preload.
	codeSplitGroupings: [["loader", "component", "notFoundComponent"]],
	loader: async (ctx) => {
		const parent = await ctx.parentMatchPromise;
		return loadPost(
			ctx,
			ctx.params.slug,
			parent.loaderData?.village?.name ?? "",
		);
	},
	head: seoHead,
	component: NewsPost,
	notFoundComponent: NotFound,
});

function NewsPost() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { post, url, more } = Route.useLoaderData();
	if (!village) return null;

	return (
		<>
			<PageHero
				title={post.title}
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Berita", to: "/berita" },
					{ label: post.title },
				]}
			/>
			<div className="site-wrap site-article">
				<article>
					<p className="site-meta">
						<time dateTime={post.published_at}>
							{longDate(post.published_at, village.time_zone)}
						</time>
						<a href={`/berita?kategori=${post.category.id}`}>
							{post.category.name}
						</a>
					</p>
					{post.cover ? (
						<figure className="site-cover">
							<MediaImage
								media={post.cover}
								sizes="(min-width: 50rem) 46rem, 100vw"
								alt={post.cover.alt ?? ""}
								eager
							/>
							{post.cover_caption ? (
								<figcaption>{post.cover_caption}</figcaption>
							) : null}
						</figure>
					) : null}
					<RichText html={post.html} />
				</article>
				<div className="site-aside is-wide">
					<ShareLinks title={post.title} url={url} />
					{more.length ? (
						<section aria-labelledby="lainnya">
							<h2 id="lainnya" className="site-display">
								Berita lainnya
							</h2>
							<ul className="site-list">
								{more.map((item) => (
									<li key={item.slug}>
										<NewsCard
											post={item}
											zone={village.time_zone}
											sizes="8rem"
											level={3}
										/>
									</li>
								))}
							</ul>
						</section>
					) : null}
				</div>
			</div>
		</>
	);
}
