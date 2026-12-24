import type { ReactNode } from "react";
import type { PublicVillageMap } from "@/api/public/model";
import { IconExternal } from "@/components/site/icons/external";
import { coordinates } from "@/lib/site/coordinates";
import { decimal } from "@/lib/site/format";
import { keyed } from "@/lib/site/keys";

const SIDES = [
	["north", "Utara"],
	["east", "Timur"],
	["south", "Selatan"],
	["west", "Barat"],
] as const;

type RegionFactsProps = {
	map: PublicVillageMap;
	hasRw: boolean;
	// The region page also names the office's coordinates.
	withCoordinates?: boolean;
};

// The village's figures, and the link to directions to its office.
export function RegionFacts({
	map,
	hasRw,
	withCoordinates,
}: Readonly<RegionFactsProps>) {
	const { facts, region, office } = map;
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
	if (withCoordinates && office)
		rows.push([
			"Koordinat kantor desa",
			coordinates(office.latitude, office.longitude),
		]);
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
		<div className="site-facts">
			{rows.length ? (
				<dl>
					{keyed(rows, ([term]) => term).map(({ key, item: [term, value] }) => (
						<div key={key}>
							<dt>{term}</dt>
							<dd>{value}</dd>
						</div>
					))}
				</dl>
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
	);
}

// What lies beyond the village on each side, written along the edges of its
// map as on a printed one. A side without a name leaves its edge empty.
export function MapWithBorders({
	map,
	children,
}: Readonly<{ map: PublicVillageMap; children: ReactNode }>) {
	const { borders } = map.facts;
	const named = SIDES.filter(([side]) => borders?.[side]?.trim());
	return (
		<div className="site-map">
			{children}
			{named.length ? (
				<>
					<h3 className="sr-only">Batas wilayah</h3>
					<dl>
						{named.map(([side, label]) => (
							<div key={side} data-side={side}>
								<dt>{label}</dt>
								<dd>{borders?.[side]}</dd>
							</div>
						))}
					</dl>
				</>
			) : null}
		</div>
	);
}

// Whether there is anything to show: facts, borders or an office point.
export function hasRegionFacts(map: PublicVillageMap): boolean {
	const { facts, office } = map;
	return Boolean(
		facts.area_m2 ||
			facts.elevation_m != null ||
			facts.district_office_distance_m != null ||
			SIDES.some(([side]) => facts.borders?.[side]?.trim()) ||
			office,
	);
}
