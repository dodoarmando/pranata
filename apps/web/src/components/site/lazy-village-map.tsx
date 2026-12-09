import { type ComponentType, useEffect, useRef, useState } from "react";
import type { PublicVillageMap } from "@/api/public/model";
import { IconPin } from "@/components/site/icons/pin";
import { SiteButton } from "@/components/ui/site";
import type { VillageMap } from "@/components/village-map";
import { textFromHtml } from "@/lib/site/seo";

type Loaded = {
	MapView: ComponentType<Parameters<typeof VillageMap>[0]>;
	data: PublicVillageMap;
};

// Leaflet's component and the full map data, boundary included: loader data
// never carries the boundary, which can be megabytes of GeoJSON. The API
// client loads here too, as the page itself fetches nothing in the browser.
const loadMap = (): Promise<Loaded> =>
	Promise.all([
		import(/* webpackChunkName: "village-map" */ "@/components/village-map"),
		import("@/api/public/client").then((client) =>
			client.getPublicVillageMap(),
		),
	]).then(([module, data]) => ({ MapView: module.VillageMap, data }));

// "0,4500° LS, 101,6500° BT".
export function coordinates(lat: number, lng: number): string {
	const part = (n: number) => Math.abs(n).toFixed(4).replace(".", ",");
	return `${part(lat)}° ${lat < 0 ? "LS" : "LU"}, ${part(lng)}° BT`;
}

type LazyVillageMapProps = {
	map: PublicVillageMap;
	label: string;
	// Load only on a tap: for a map that is already on screen at first paint,
	// which would otherwise load at once (D-20).
	tapOnly?: boolean;
};

// A static placeholder until the visitor taps it or scrolls near it (only a
// tap with `tapOnly`); only then do Leaflet, the map data and the tiles load,
// so the map adds nothing to the first load and makes no third-party request
// before that (D-57, D-20, D-08).
export function LazyVillageMap({ map, label, tapOnly }: LazyVillageMapProps) {
	const box = useRef<HTMLDivElement>(null);
	const asked = useRef(false);
	const [active, setActive] = useState(false);
	const [loaded, setLoaded] = useState<Loaded | null>(null);
	const [failed, setFailed] = useState(false);

	useEffect(() => {
		const node = box.current;
		if (tapOnly || !node || typeof IntersectionObserver === "undefined") return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					observer.disconnect();
					setActive(true);
				}
			},
			{ rootMargin: "200px" },
		);
		observer.observe(node);
		return () => observer.disconnect();
	}, [tapOnly]);

	useEffect(() => {
		if (!active) return;
		let live = true;
		loadMap().then(
			(result) => live && setLoaded(result),
			() => live && setFailed(true),
		);
		return () => {
			live = false;
		};
	}, [active]);

	// A tap removed the button: keep the keyboard on the map instead (Leaflet
	// later puts the map in the tab order).
	useEffect(() => {
		const node = box.current?.querySelector("section");
		if (!loaded || !asked.current || !node) return;
		node.tabIndex = -1;
		node.focus();
	}, [loaded]);

	if (loaded) {
		const { MapView, data } = loaded;
		return (
			<div ref={box} className="home-map">
				<MapView
					tile={data.tile}
					office={data.office ?? null}
					landmarks={data.landmarks}
					boundary={data.boundary ?? null}
					label={label}
				/>
			</div>
		);
	}
	const { office, tile } = map;
	return (
		<div ref={box} className="home-map">
			<p>
				<IconPin />
				{office
					? `Kantor desa: ${coordinates(office.latitude, office.longitude)}`
					: label}
			</p>
			{failed ? (
				<p role="status">Peta tidak dapat dimuat.</p>
			) : (
				<SiteButton
					variant="outline"
					onClick={() => {
						asked.current = true;
						setActive(true);
					}}
				>
					Tampilkan peta interaktif
				</SiteButton>
			)}
			<small>{textFromHtml(tile.attribution)}</small>
		</div>
	);
}
