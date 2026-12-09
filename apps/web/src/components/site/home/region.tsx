import type { PublicVillageMap } from "@/api/public/model";
import { LazyVillageMap } from "@/components/site/lazy-village-map";
import { hasRegionFacts, RegionFacts } from "@/components/site/region-facts";
import { HomeSection } from "./section";

type RegionProps = {
	map: PublicVillageMap | null;
	name: string;
	hasRw: boolean;
};

// The village's facts and borders beside its map; hidden while it has
// neither facts nor an office point.
export function Region({ map, name, hasRw }: RegionProps) {
	if (!map || !hasRegionFacts(map)) return null;
	return (
		<HomeSection
			id="wilayah-judul"
			title="Wilayah desa"
			more={["/wilayah", "Selengkapnya"]}
		>
			<div className="home-region">
				<LazyVillageMap map={map} label={`Peta wilayah Desa ${name}`} />
				<RegionFacts map={map} hasRw={hasRw} />
			</div>
		</HomeSection>
	);
}
