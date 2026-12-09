import type { PublicEdition } from "@/api/public/model";
import {
	DIMENSION_LABELS,
	formatScore,
	STATUS_LABELS,
} from "@/lib/indeks-desa";

// The scale as the ministry names it (D-29).
export const SCALE_LABELS = {
	indeks_desa: "Indeks Desa (0–100)",
	idm: "IDM (0–1)",
} as const;

// A score's unit count as a share of the whole scale: 7312 → 73.12%.
const percent = (units: number) => `${units / 100}%`;

// "Naik 3,57 poin dari edisi 2024", for the change from the previous
// Edition on the same scale; null across scales or without a change.
function change(edition: PublicEdition): string | null {
	const units = edition.change_units;
	if (units == null) return null;
	const from = `dari edisi ${edition.year - 1}`;
	if (units === 0) return `Tidak berubah ${from}`;
	const amount = formatScore(Math.abs(units), edition.scale);
	const unit = edition.scale === "indeks_desa" ? " poin" : "";
	return `${units > 0 ? "Naik" : "Turun"} ${amount}${unit} ${from}`;
}

type EditionCardProps = {
	edition: PublicEdition;
	// The heading level under the page's own outline.
	level: 2 | 3;
};

// One Edition of the Indeks Desa (or the IDM before 2024): score, status and
// a bar for each dimension.
export function EditionCard({ edition, level }: Readonly<EditionCardProps>) {
	const Heading = level === 2 ? "h2" : "h3";
	const whole = edition.scale === "idm" ? 1 : 100;
	const moved = change(edition);
	return (
		<article className="home-card site-edition">
			<header>
				<Heading>Edisi {edition.year}</Heading>
				<span className="site-tag">{SCALE_LABELS[edition.scale]}</span>
			</header>
			<p className="site-edition-score">
				<strong>{formatScore(edition.score_units, edition.scale)}</strong>
				<small>dari {whole}</small>
				<span className="site-edition-status">
					{STATUS_LABELS[edition.status]}
				</span>
			</p>
			{moved ? <p>{moved}</p> : null}
			<ul className="site-bars">
				{edition.dimensions.map(({ dimension, score_units }) => {
					const label = DIMENSION_LABELS[dimension];
					const score = formatScore(score_units, edition.scale);
					return (
						<li key={dimension}>
							<div>
								<span>{label}</span>
								<b>{score}</b>
							</div>
							{/* The score beside the label says it; the bar only shows it. */}
							<div aria-hidden="true" className="site-bar-track">
								<i style={{ width: percent(score_units) }} />
							</div>
						</li>
					);
				})}
			</ul>
		</article>
	);
}
