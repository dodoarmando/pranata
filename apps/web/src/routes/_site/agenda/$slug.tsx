import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { getPublicEvent } from "@/api/public/client";
import { IconAlert } from "@/components/site/icons/alert";
import { IconCalendar } from "@/components/site/icons/calendar";
import { IconClock } from "@/components/site/icons/clock";
import { IconPin } from "@/components/site/icons/pin";
import { MediaImage } from "@/components/site/media-image";
import { NotFound } from "@/components/site/not-found";
import { PageHero } from "@/components/site/page-hero";
import { RichText } from "@/components/site/rich-text";
import { ShareLinks } from "@/components/site/share-links";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { clock, longDate, weekday } from "@/lib/site/format";
import { loadDetail } from "@/lib/site/load-detail";
import { siteOrigin } from "@/lib/site/origin";
import { seoHead } from "@/lib/site/route-options";
import { type Seo, textFromHtml } from "@/lib/site/seo";
import { eventJsonLd } from "@/lib/site/structured-data";

// The Event, or a 301 for an old Slug (D-25) or a 404. Server only (D-08).
const loadEvent = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, slug: string) => {
		const event = await loadDetail(() => getPublicEvent(slug), "/agenda/$slug");
		const path = `/agenda/${event.slug}`;
		const url = `${siteOrigin()}${path}`;
		const seo: Seo = {
			title: event.title,
			description: textFromHtml(event.html),
			path,
			image: event.cover,
			jsonLd: [eventJsonLd(event, url)],
		};
		return { seo, event, url };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/agenda/$slug")({
	// The loader, the page and its 404 share one chunk: no separate preload.
	codeSplitGroupings: [["loader", "component", "notFoundComponent"]],
	loader: (ctx) => loadEvent(ctx, ctx.params.slug),
	head: seoHead,
	component: EventPage,
	notFoundComponent: NotFound,
});

function EventPage() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { event, url } = Route.useLoaderData();
	if (!village) return null;
	const zone = village.time_zone;

	return (
		<>
			<PageHero
				title={event.title}
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Agenda", to: "/agenda" },
					{ label: event.title },
				]}
			/>
			<div className="site-wrap site-article">
				<article>
					{event.cancelled ? (
						<p className="site-alert">
							<IconAlert />
							<span>
								<strong>Dibatalkan.</strong>
								{event.cancellation_note ? ` ${event.cancellation_note}` : null}
							</span>
						</p>
					) : null}
					<p className="site-meta">
						<span>
							<IconCalendar />
							<time dateTime={event.starts_at}>
								{weekday(event.starts_at, zone)},{" "}
								{longDate(event.starts_at, zone)}
							</time>
						</span>
						<span>
							<IconClock />
							{clock(event.starts_at, zone)}
							{" – "}
							{clock(event.ends_at, zone)}
						</span>
						<span>
							<IconPin />
							{event.location}
						</span>
						<a href={`/agenda?kategori=${event.category.id}`}>
							{event.category.name}
						</a>
					</p>
					{event.cover ? (
						<figure className="site-cover">
							<MediaImage
								media={event.cover}
								sizes="(min-width: 50rem) 46rem, 100vw"
								alt={event.cover.alt ?? ""}
								eager
							/>
						</figure>
					) : null}
					<RichText html={event.html} />
				</article>
				<div className="site-aside">
					<ShareLinks title={event.title} url={url} />
				</div>
			</div>
		</>
	);
}
