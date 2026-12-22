import type { PublicHolder, TenureKind } from "@/api/public/model";
import { initials } from "@/components/site/head-welcome";
import { MediaImage } from "@/components/site/media-image";

// "Pj." and "Plt." mark an appointee and an acting holder; a definitive
// Tenure has no mark.
export const KIND_MARKS: Record<TenureKind, string | null> = {
	definitive: null,
	appointee: "Pj.",
	acting: "Plt.",
};

// A card of the village head or of an official; a vacant Position reads
// "Belum terisi". The home page and the government page show the same card.
export function OfficialCard({ holder }: Readonly<{ holder: PublicHolder }>) {
	const { official, title, kind } = holder;
	const mark = kind ? KIND_MARKS[kind] : null;
	return (
		<li className="home-card">
			{official?.photo ? (
				<MediaImage media={official.photo} sizes="3.5rem" />
			) : (
				<span aria-hidden="true">
					{official ? initials(official.name) : "—"}
				</span>
			)}
			<div>
				<strong>{official ? official.name : "Belum terisi"}</strong>
				{title}
			</div>
			{mark ? <small className="site-mark-tag">{mark}</small> : null}
		</li>
	);
}
