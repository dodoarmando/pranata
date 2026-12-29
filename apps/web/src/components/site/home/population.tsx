import type { PublicPopulation } from "@/api/public/model";
import { FigureBars, FigureTotals } from "@/components/site/figures";
import { AGE_BANDS, asOfNote } from "@/lib/site/figures";
import { HomeSection } from "./section";

// The totals and the age bands (D-89); hidden while there are no figures.
// Hamlets, education and occupation stay on the page: together they can be over
// thirty lines.
export function Population({
	figures,
}: Readonly<{ figures: PublicPopulation | null }>) {
	if (!figures) return null;
	return (
		<HomeSection
			id="penduduk-judul"
			title="Data penduduk"
			note={asOfNote(figures)}
			more={["/penduduk", "Data penduduk lengkap"]}
			className="is-ruled"
		>
			<FigureTotals figures={figures} />
			<div className="home-ages">
				<h3>Menurut umur</h3>
				<FigureBars
					rows={figures.ages.map((people, band) => ({
						label: AGE_BANDS[band] ?? "",
						people,
					}))}
				/>
			</div>
		</HomeSection>
	);
}
