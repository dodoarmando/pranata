import type { PublicPartner } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { keyed } from "@/lib/site/keys";
import { HomeSection } from "./section";

// The Partners' logos; a logo links only when the Partner has an address.
export function Partners({ items }: Readonly<{ items: PublicPartner[] }>) {
	if (!items.length) return null;
	return (
		<HomeSection id="mitra-judul" title="Mitra desa" className="is-ruled">
			<ul className="home-partners">
				{keyed(items, (partner) => partner.name).map(
					({ key, item: partner }) => {
						const logo = (
							<MediaImage media={partner.logo} sizes="10rem" alt="" />
						);
						return (
							<li key={key}>
								{partner.url ? (
									<a href={partner.url} target="_blank" rel="noopener">
										{logo}
										<span>{partner.name}</span>
									</a>
								) : (
									<div>
										{logo}
										<span>{partner.name}</span>
									</div>
								)}
							</li>
						);
					},
				)}
			</ul>
		</HomeSection>
	);
}
