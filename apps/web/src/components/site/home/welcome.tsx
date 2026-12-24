import type { PublicHolder, PublicWelcome } from "@/api/public/model";
import { HeadWelcome } from "@/components/site/head-welcome";
import { OfficialCard } from "@/components/site/official-card";
import { keyed } from "@/lib/site/keys";
import { HomeSection } from "./section";

type WelcomeProps = {
	welcome: PublicWelcome | null;
	// The head and the first officials, each with a holder.
	officials: PublicHolder[];
	zone: string;
};

// The Head's Welcome, signed by the village head's Tenure (D-24), beside the
// village officials; hidden when both are empty.
export function Welcome({ welcome, officials, zone }: WelcomeProps) {
	if (!welcome && !officials.length) return null;
	return (
		<HomeSection
			id="sambutan-judul"
			title={welcome ? "Sambutan Kepala Desa" : "Perangkat desa"}
			more={["/pemerintahan", "Struktur lengkap"]}
			className="is-marble"
		>
			{welcome ? <HeadWelcome welcome={welcome} zone={zone} /> : null}
			{officials.length ? (
				<div className="home-officials">
					{welcome ? <h3>Perangkat desa</h3> : null}
					<ul className="site-people">
						{keyed(officials, (holder) => holder.title).map(({ key, item }) => (
							<OfficialCard key={key} holder={item} />
						))}
					</ul>
				</div>
			) : null}
		</HomeSection>
	);
}
