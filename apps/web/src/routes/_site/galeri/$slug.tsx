import { createFileRoute, useLoaderData } from "@tanstack/react-router";
import { createIsomorphicFn } from "@tanstack/react-start";
import { type ComponentType, type MouseEvent, useState } from "react";
import { getPublicAlbum } from "@/api/public/client";
import type { PublicPhoto } from "@/api/public/model";
import { IconCalendar } from "@/components/site/icons/calendar";
import { MediaImage } from "@/components/site/media-image";
import { NotFound } from "@/components/site/not-found";
import { PageHero } from "@/components/site/page-hero";
import { pickVariant } from "@/lib/media";
import { type DocumentTarget, loadDocument } from "@/lib/site/document-load";
import { longDate } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";
import { loadDetail } from "@/lib/site/load-detail";
import { seoHead } from "@/lib/site/route-options";
import type { Seo } from "@/lib/site/seo";

// The Album, or a 301 for an old Slug (D-25) or a 404. Server only (D-08).
const loadAlbum = createIsomorphicFn()
	.server(async (_ctx: DocumentTarget, slug: string) => {
		const album = await loadDetail(() => getPublicAlbum(slug), "/galeri/$slug");
		const seo: Seo = {
			title: album.title,
			description: album.description,
			path: `/galeri/${album.slug}`,
			image: album.photos[0]?.photo,
		};
		return { seo, album };
	})
	.client(loadDocument);

export const Route = createFileRoute("/_site/galeri/$slug")({
	// The loader, the page and its 404 share one chunk: no separate preload.
	codeSplitGroupings: [["loader", "component", "notFoundComponent"]],
	loader: (ctx) => loadAlbum(ctx, ctx.params.slug),
	head: seoHead,
	component: AlbumPage,
	notFoundComponent: NotFound,
});

type LightboxView = {
	Lightbox: ComponentType<{
		photos: PublicPhoto[];
		start: number;
		open: boolean;
		onClose: () => void;
	}>;
	start: number;
	open: boolean;
	// A new opening remounts the lightbox at its photo.
	opening: number;
};

function AlbumPage() {
	const village = useLoaderData({
		from: "/_site",
		select: (data) => data.village,
	});
	const { album } = Route.useLoaderData();
	const [view, setView] = useState<LightboxView | null>(null);
	if (!village) return null;

	// A plain left click opens the lightbox, loaded on demand; a click with a
	// modifier, and every visit without JavaScript, follows the link to the
	// full-size photo.
	const open = (event: MouseEvent<HTMLAnchorElement>, index: number) => {
		if (
			event.button !== 0 ||
			event.metaKey ||
			event.ctrlKey ||
			event.shiftKey ||
			event.altKey
		) {
			return;
		}
		event.preventDefault();
		// Safari does not focus a link on click; the dialog hands focus back to it.
		event.currentTarget.focus();
		import(
			/* webpackChunkName: "lightbox" */ "@/components/site/lightbox"
		).then(({ Lightbox }) =>
			setView((prev) => ({
				Lightbox,
				start: index,
				open: true,
				opening: (prev?.opening ?? 0) + 1,
			})),
		);
	};

	return (
		<>
			<PageHero
				title={album.title}
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Galeri", to: "/galeri" },
					{ label: album.title },
				]}
				lead={album.description ?? undefined}
			/>
			<section className="site-sec" aria-label="Foto album">
				<div className="site-wrap">
					<p className="site-metas site-album-meta">
						{album.held_on ? (
							<span>
								<IconCalendar />
								{longDate(album.held_on, village.time_zone)}
							</span>
						) : null}
						<span>{album.photos.length} foto</span>
					</p>
					<ul className="site-photos">
						{keyed(
							album.photos.map((photo, index) => ({ photo, index })),
							({ photo }) => photo.photo.variants[0]?.url ?? "",
						).map(({ key, item: { photo: item, index } }) => {
							const caption = item.caption || `foto ${index + 1}`;
							return (
								<li key={key}>
									<a
										href={
											pickVariant(item.photo.variants, Number.POSITIVE_INFINITY)
												?.url
										}
										aria-label={`Perbesar foto: ${caption}`}
										onClick={(event) => open(event, index)}
									>
										<MediaImage
											media={item.photo}
											sizes="(min-width: 64rem) 18rem, (min-width: 40rem) 33vw, 50vw"
										/>
									</a>
								</li>
							);
						})}
					</ul>
				</div>
			</section>
			{view ? (
				<view.Lightbox
					key={view.opening}
					photos={album.photos}
					start={view.start}
					open={view.open}
					onClose={() => setView({ ...view, open: false })}
				/>
			) : null}
		</>
	);
}
