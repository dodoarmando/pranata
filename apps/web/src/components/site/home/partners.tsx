import type { PublicPartner } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { keyed } from "@/lib/site/keys";
import { HomeSection } from "./section";

// The Partners' logos; a logo links only when the Partner has an address.
export function Partners({ items }: Readonly<{ items: PublicPartner[] }>) {
	if (!items.length) return null;
	return (
		<HomeSection id="mitra-judul" title="Mitra desa">
			<ul className="home-partners">
				{keyed(items, (partner) => partner.name).map(
					({ key, item: partner }) => {
						const logo = (
							<MediaImage
								media={partner.logo}
								sizes="10rem"
								alt={partner.name}
							/>
						);
						return (
							<li key={key} className="home-card">
								{partner.url ? (
									<a href={partner.url} target="_blank" rel="noopener">
										{logo}
									</a>
								) : (
									logo
								)}
							</li>
						);
					},
				)}
			</ul>
		</HomeSection>
	);
}
