import type { PublicWelcome } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { longDate } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";

// "SW" for the avatar of an Official without a photo.
export function initials(name: string): string {
	return name
		.split(/\s+/)
		.slice(0, 2)
		.map((word) => word[0])
		.join("")
		.toUpperCase();
}

// The Head's Welcome, signed by the village head's Tenure (D-24): the home
// page and the government page show the same block.
export function HeadWelcome({
	welcome,
	zone,
}: Readonly<{ welcome: PublicWelcome; zone: string }>) {
	const signer = welcome.signer;
	return (
		<div className="home-welcome">
			{welcome.portrait ? (
				<MediaImage
					media={welcome.portrait}
					sizes="10rem"
					alt={signer ? `Foto ${signer.name}` : ""}
				/>
			) : null}
			<figure>
				<blockquote>
					{keyed(welcome.paragraphs, (text) => text).map(({ key, item }) => (
						<p key={key}>{item}</p>
					))}
				</blockquote>
				{signer ? (
					<figcaption>
						{signer.name} · {signer.title}
						{signer.ends_on
							? ` (${longDate(signer.starts_on, zone)}–${longDate(signer.ends_on, zone)})`
							: null}
					</figcaption>
				) : null}
			</figure>
		</div>
	);
}
