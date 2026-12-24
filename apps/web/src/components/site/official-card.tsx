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

// The village head or an official in a list of people; a vacant Position reads
// "Belum terisi". The home page and the government page show the same entry.
export function OfficialCard({ holder }: Readonly<{ holder: PublicHolder }>) {
	const { official, title, kind } = holder;
	const mark = kind ? KIND_MARKS[kind] : null;
	return (
		<li>
			{official?.photo ? (
				<MediaImage
					media={official.photo}
					sizes="(min-width: 40rem) 14rem, 45vw"
				/>
			) : (
				<span aria-hidden="true" className="site-initials">
					{official ? initials(official.name) : "—"}
				</span>
			)}
			<div>
				<strong>
					{mark ? <small>{mark}</small> : null}
					{official ? official.name : "Belum terisi"}
				</strong>
				{title}
			</div>
		</li>
	);
}
