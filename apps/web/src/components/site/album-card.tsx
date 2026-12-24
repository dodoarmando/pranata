import type { PublicAlbumSummary } from "@/api/public/model";
import { IconImage } from "@/components/site/icons/image";
import { MediaImage } from "@/components/site/media-image";
import { longDate } from "@/lib/site/format";

type AlbumCardProps = {
	album: PublicAlbumSummary;
	zone: string;
	// The rendered width of the cover, for `srcset`.
	sizes: string;
	// The heading level under the page's own outline.
	level: 2 | 3;
};

// One Album as one link: the home page's and the gallery's.
export function AlbumCard({ album, zone, sizes, level }: AlbumCardProps) {
	const Heading = level === 2 ? "h2" : "h3";
	return (
		<a href={`/galeri/${album.slug}`} className="site-album">
			{album.cover ? (
				<MediaImage media={album.cover} sizes={sizes} />
			) : (
				<span className="site-album-empty" aria-hidden="true">
					<IconImage />
				</span>
			)}
			<Heading className="site-display">{album.title}</Heading>
			<p>
				{album.photo_count} foto
				{album.held_on ? `, ${longDate(album.held_on, zone)}` : null}
			</p>
		</a>
	);
}
