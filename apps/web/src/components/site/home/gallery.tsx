import type { PublicAlbumSummary } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { HomeSection } from "./section";

// The newest Albums.
export function Gallery({ items }: Readonly<{ items: PublicAlbumSummary[] }>) {
	if (!items.length) return null;
	return (
		<HomeSection
			id="galeri-judul"
			title="Galeri"
			more={["/galeri", "Semua album"]}
		>
			<ul className="home-albums">
				{items.map((album) => (
					<li key={album.slug}>
						<a href={`/galeri/${album.slug}`} className="home-card">
							{album.cover ? (
								<MediaImage
									media={album.cover}
									sizes="(min-width: 64rem) 18rem, 50vw"
								/>
							) : null}
							<h3>{album.title}</h3>
							<small>{album.photo_count} foto</small>
						</a>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
