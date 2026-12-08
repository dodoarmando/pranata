import type { PublicHolder, PublicWelcome } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { longDate } from "@/lib/site/format";
import { HomeSection } from "./section";

type WelcomeProps = {
	welcome: PublicWelcome | null;
	// The head and the first officials, each with a holder.
	officials: PublicHolder[];
	zone: string;
};

// "SW" for the avatar of an Official without a photo.
function initials(name: string): string {
	return name
		.split(/\s+/)
		.slice(0, 2)
		.map((word) => word[0])
		.join("")
		.toUpperCase();
}

// The Head's Welcome, signed by the village head's Tenure (D-24), beside the
// village officials; hidden when both are empty.
export function Welcome({ welcome, officials, zone }: WelcomeProps) {
	if (!welcome && !officials.length) return null;
	const signer = welcome?.signer;
	return (
		<HomeSection
			id="sambutan-judul"
			title={welcome ? "Sambutan Kepala Desa" : "Perangkat desa"}
			more={["/pemerintahan", "Struktur lengkap"]}
		>
			<div className="home-gov">
				{welcome ? (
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
								{welcome.paragraphs.map((text) => (
									<p key={text}>{text}</p>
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
				) : null}
				{officials.length ? (
					<div>
						{welcome ? <h3>Perangkat desa</h3> : null}
						<ul className="home-people">
							{officials.map(({ title, official }) => (
								<li key={title} className="home-card">
									{official?.photo ? (
										<MediaImage media={official.photo} sizes="3.5rem" />
									) : (
										<span aria-hidden="true">
											{initials(official?.name ?? "")}
										</span>
									)}
									<div>
										<strong>{official?.name}</strong>
										{title}
									</div>
								</li>
							))}
						</ul>
					</div>
				) : null}
			</div>
		</HomeSection>
	);
}
