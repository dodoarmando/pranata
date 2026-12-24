import type { PublicAlbumSummary } from "@/api/public/model";
import { AlbumCard } from "@/components/site/album-card";
import { HomeSection } from "./section";

type GalleryProps = { items: PublicAlbumSummary[]; zone: string };

// The newest Albums.
export function Gallery({ items, zone }: GalleryProps) {
	if (!items.length) return null;
	return (
		<HomeSection
			id="galeri-judul"
			title="Galeri"
			more={["/galeri", "Semua album"]}
			wide
		>
			<ul className="home-albums">
				{items.map((album) => (
					<li key={album.slug}>
						<AlbumCard
							album={album}
							zone={zone}
							sizes={`(min-width: 64rem) ${Math.round(75 / items.length)}rem, 50vw`}
							level={3}
						/>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
