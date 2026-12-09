import type { PublicVillageMap } from "@/api/public/model";
import { IconExternal } from "@/components/site/icons/external";
import { LazyVillageMap } from "@/components/site/lazy-village-map";
import { decimal } from "@/lib/site/format";
import { HomeSection } from "./section";

const SIDES = [
	["north", "Utara"],
	["east", "Timur"],
	["south", "Selatan"],
	["west", "Barat"],
] as const;

type RegionProps = {
	map: PublicVillageMap | null;
	name: string;
	hasRw: boolean;
};

// The village's facts and borders beside its map; hidden while it has
// neither facts nor an office point.
export function Region({ map, name, hasRw }: RegionProps) {
	if (!map) return null;
	const { facts, region, office } = map;
	const borders = SIDES.filter(([side]) => facts.borders?.[side]?.trim());
	const rows: [string, string][] = [];
	if (facts.area_m2)
		rows.push(["Luas wilayah", `${decimal(facts.area_m2 / 1e6)} km²`]);
	if (facts.elevation_m != null)
		rows.push(["Ketinggian", `${decimal(facts.elevation_m)} mdpl`]);
	if (facts.district_office_distance_m != null)
		rows.push([
			"Jarak ke kecamatan",
			`${decimal(facts.district_office_distance_m / 1e3)} km`,
		]);
	if (!rows.length && !borders.length && !office) return null;
	if (region.hamlets)
		rows.push(
			hasRw
				? [
						`${region.hamlet_term} / RW / RT`,
						`${region.hamlets} / ${region.rws} / ${region.rts}`,
					]
				: [`${region.hamlet_term} / RT`, `${region.hamlets} / ${region.rts}`],
		);

	return (
		<HomeSection
			id="wilayah-judul"
			title="Wilayah desa"
			more={["/wilayah", "Selengkapnya"]}
		>
			<div className="home-region">
				<LazyVillageMap map={map} label={`Peta wilayah Desa ${name}`} />
				<div>
					{rows.length ? (
						<dl className="home-card home-facts">
							{rows.map(([term, value]) => (
								<div key={term}>
									<dt>{term}</dt>
									<dd>{value}</dd>
								</div>
							))}
						</dl>
					) : null}
					{borders.length ? (
						<div className="home-card home-facts">
							<h3>Batas wilayah</h3>
							<dl>
								{borders.map(([side, label]) => (
									<div key={side}>
										<dt>{label}</dt>
										<dd>{facts.borders?.[side]}</dd>
									</div>
								))}
							</dl>
						</div>
					) : null}
					{office && map.directions_url ? (
						<a
							href={map.directions_url}
							target="_blank"
							rel="noopener"
							className="site-btn site-btn-outline"
						>
							Petunjuk arah
							<IconExternal />
						</a>
					) : null}
				</div>
			</div>
		</HomeSection>
	);
}
