import type { PublicPopulation, ShownCount } from "@/api/public/model";
import { barWidths, shownCount } from "@/lib/site/figures";

// The four totals.
export function FigureTotals({
	figures,
}: Readonly<{
	figures: Pick<PublicPopulation, "people" | "families" | "male" | "female">;
}>) {
	const totals = [
		["Penduduk", figures.people],
		["Keluarga", figures.families],
		["Laki-laki", figures.male],
		["Perempuan", figures.female],
	] as const;
	return (
		<dl className="site-totals">
			{totals.map(([label, count]) => (
				<div key={label}>
					<dt>{label}</dt>
					<dd>{shownCount(count)}</dd>
				</div>
			))}
		</dl>
	);
}

// Figures of one kind beside each other, drawn as CSS bars (D-08).
export function FigureBars({
	rows,
}: Readonly<{ rows: { label: string; people: ShownCount }[] }>) {
	const widths = barWidths(rows.map((row) => row.people));
	return (
		<ul className="site-figure-bars">
			{rows.map(({ label, people }, index) => {
				const width = widths[index] ?? null;
				return (
					<li key={label}>
						<span>{label}</span>
						<b>{shownCount(people)}</b>
						{/* The words say it; the bar only shows it. Without one, its
						    place stays, so that the rows keep their height. */}
						<i
							aria-hidden="true"
							style={
								width === null
									? { visibility: "hidden" }
									: { backgroundSize: `${width}% 100%` }
							}
						/>
					</li>
				);
			})}
		</ul>
	);
}
