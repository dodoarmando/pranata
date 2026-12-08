import { type ComponentType, useEffect, useRef, useState } from "react";
import type { PublicVillageMap } from "@/api/public/model";
import { IconPin } from "@/components/site/icons";
import { SiteButton } from "@/components/ui/site";
import type { VillageMap } from "@/components/village-map";
import { textFromHtml } from "@/lib/site/seo";

type MapComponent = ComponentType<Parameters<typeof VillageMap>[0]>;

const loadMap = () =>
	import(/* webpackChunkName: "village-map" */ "@/components/village-map").then(
		(module) => module.VillageMap,
	);

// "0,4500° LS, 101,6500° BT".
function coordinates(lat: number, lng: number): string {
	const part = (n: number) => Math.abs(n).toFixed(4).replace(".", ",");
	return `${part(lat)}° ${lat < 0 ? "LS" : "LU"}, ${part(lng)}° BT`;
}

type LazyVillageMapProps = { map: PublicVillageMap; label: string };

// A static placeholder until the visitor taps it or scrolls near it; only
// then do Leaflet and the tiles load, so the map adds nothing to the first
// load and makes no third-party request before that (D-57, D-20, D-08).
export function LazyVillageMap({ map, label }: LazyVillageMapProps) {
	const box = useRef<HTMLDivElement>(null);
	const asked = useRef(false);
	const [MapView, setMapView] = useState<MapComponent | null>(null);

	useEffect(() => {
		const node = box.current;
		if (!node || typeof IntersectionObserver === "undefined") return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					observer.disconnect();
					void loadMap().then((map) => setMapView(() => map));
				}
			},
			{ rootMargin: "200px" },
		);
		observer.observe(node);
		return () => observer.disconnect();
	}, []);

	// A tap removed the button: keep the keyboard on the map instead (Leaflet
	// later puts the map in the tab order).
	useEffect(() => {
		const map = box.current?.querySelector("section");
		if (!MapView || !asked.current || !map) return;
		map.tabIndex = -1;
		map.focus();
	}, [MapView]);

	const { office, tile } = map;
	return (
		<div ref={box} className="home-map">
			{MapView ? (
				<MapView
					tile={tile}
					office={office ?? null}
					landmarks={map.landmarks}
					boundary={map.boundary ?? null}
					label={label}
				/>
			) : (
				<>
					<p>
						<IconPin />
						{office
							? `Kantor desa: ${coordinates(office.latitude, office.longitude)}`
							: label}
					</p>
					<SiteButton
						variant="outline"
						onClick={() => {
							asked.current = true;
							void loadMap().then((map) => setMapView(() => map));
						}}
					>
						Tampilkan peta interaktif
					</SiteButton>
					<small>{textFromHtml(tile.attribution)}</small>
				</>
			)}
		</div>
	);
}
