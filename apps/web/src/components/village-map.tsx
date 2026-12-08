import type { Map as LeafletMap } from "leaflet";
import { useEffect, useRef, useState } from "react";
import type { Landmark, LatLng, TileInfo } from "@/api/public/model";
import { CATEGORY_LABELS } from "@/lib/landmark-labels";

type Leaflet = typeof import("leaflet");

interface Ready {
	L: Leaflet;
	map: LeafletMap;
}

// Indonesia as a whole, for a village that has neither office nor boundary yet.
const FALLBACK_CENTRE: [number, number] = [-2.5, 118];
const FALLBACK_ZOOM = 4;
const OFFICE_ZOOM = 15;

// Fallback when the page sets no --primary (the product colour).
const PRIMARY = "#006d4b";

const officeSvg = (fill: string) =>
	`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 32" width="30" height="40" aria-hidden="true"><path d="M12 1C6 1 1.5 5.5 1.5 11.2 1.5 19 12 31 12 31s10.5-12 10.5-19.8C22.5 5.5 18 1 12 1z" fill="${fill}" stroke="#fff" stroke-width="2"/><circle cx="12" cy="11" r="4" fill="#fff"/></svg>`;
// 24 px: a Landmark marker is a touch target (WCAG 2.5.8).
const landmarkSvg = (fill: string) =>
	`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" width="24" height="24" aria-hidden="true"><circle cx="10" cy="10" r="7" fill="${fill}" stroke="#fff" stroke-width="2.5"/></svg>`;

// A Landmark's popup: its name over its category. Built from text nodes, so a
// name is never read as HTML.
function landmarkPopup(landmark: Landmark): HTMLElement {
	const box = document.createElement("div");
	const name = document.createElement("strong");
	name.textContent = landmark.name;
	box.append(
		name,
		document.createElement("br"),
		CATEGORY_LABELS[landmark.category],
	);
	return box;
}

const round6 = (value: number) => Math.round(value * 1e6) / 1e6;

/**
 * A Leaflet map of the village. Leaflet and its stylesheet load on demand in
 * an effect, so no route's initial bundle carries them (D-08, D-57). The
 * stylesheet's chunk is named "leaflet", so the public e2e can tell when the
 * map loads.
 */
export function VillageMap({
	tile,
	office,
	landmarks,
	boundary,
	onPick,
	label,
}: Readonly<{
	tile: TileInfo;
	office: LatLng | null;
	landmarks: Landmark[];
	boundary: object | null;
	onPick?: (point: LatLng) => void;
	label: string;
}>) {
	const container = useRef<HTMLDivElement>(null);
	const [ready, setReady] = useState<Ready | null>(null);
	const pickable = Boolean(onPick);
	const onPickRef = useRef(onPick);
	onPickRef.current = onPick;
	const fitted = useRef(false);

	useEffect(() => {
		const node = container.current;
		if (!node) return;
		let cancelled = false;
		let created: LeafletMap | null = null;
		void Promise.all([
			import("leaflet"),
			import(/* webpackChunkName: "leaflet" */ "leaflet/dist/leaflet.css"),
		]).then(([module]) => {
			if (cancelled) return;
			const L = module.default ?? module;
			const map = L.map(node, { zoomControl: false }).setView(
				FALLBACK_CENTRE,
				FALLBACK_ZOOM,
			);
			L.control
				.zoom({ zoomInTitle: "Perbesar", zoomOutTitle: "Perkecil" })
				.addTo(map);
			map.on("click", (event) => {
				onPickRef.current?.({
					latitude: round6(event.latlng.lat),
					longitude: round6(event.latlng.lng),
				});
			});
			created = map;
			setReady({ L, map });
		});
		return () => {
			cancelled = true;
			created?.remove();
			fitted.current = false;
			setReady(null);
		};
	}, []);

	useEffect(() => {
		if (!ready) return;
		const layer = ready.L.tileLayer(tile.url_template, {
			attribution: tile.attribution,
			maxZoom: tile.max_zoom,
		}).addTo(ready.map);
		return () => {
			layer.remove();
		};
	}, [ready, tile.url_template, tile.attribution, tile.max_zoom]);

	useEffect(() => {
		if (!ready) return;
		const { L, map } = ready;
		const icon = (html: string, size: [number, number], inactive: boolean) =>
			L.divIcon({
				className: inactive ? "opacity-40" : "",
				html,
				iconSize: size,
				iconAnchor: [size[0] / 2, size[1]],
			});
		// The markers take the Village's colour from the page (the site layout
		// sets --primary).
		const fill =
			getComputedStyle(map.getContainer())
				.getPropertyValue("--primary")
				.trim() || PRIMARY;
		const group = L.layerGroup().addTo(map);
		for (const landmark of landmarks) {
			const marker = L.marker([landmark.latitude, landmark.longitude], {
				icon: icon(landmarkSvg(fill), [24, 24], !landmark.is_active),
				title: landmark.name,
				alt: landmark.name,
				// Where a click picks a point (the admin screen, which lists the
				// Landmarks beside the map), a marker must not catch it.
				interactive: !pickable,
				keyboard: !pickable,
			}).addTo(group);
			if (!pickable) marker.bindPopup(landmarkPopup(landmark));
		}
		if (office) {
			L.marker([office.latitude, office.longitude], {
				icon: icon(officeSvg(fill), [30, 40], false),
				interactive: false,
				keyboard: false,
			}).addTo(group);
		}
		return () => {
			group.remove();
		};
	}, [ready, office, landmarks, pickable]);

	useEffect(() => {
		if (!ready) return;
		const { L, map } = ready;
		if (!boundary) return;
		const layer = L.geoJSON(boundary as never, {
			style: { color: "#006d4b", weight: 3, fillOpacity: 0.08 },
			interactive: false,
		}).addTo(map);
		const bounds = layer.getBounds();
		if (bounds.isValid()) map.fitBounds(bounds, { padding: [16, 16] });
		fitted.current = true;
		return () => {
			layer.remove();
		};
	}, [ready, boundary]);

	// Without a boundary, the first view centres on the office once.
	useEffect(() => {
		if (!ready || fitted.current || boundary) return;
		if (office) {
			ready.map.setView([office.latitude, office.longitude], OFFICE_ZOOM);
			fitted.current = true;
		}
	}, [ready, office, boundary]);

	return (
		<section
			ref={container}
			aria-label={label}
			className={`relative isolate z-0 h-80 w-full overflow-hidden rounded-lg border bg-muted${onPick ? " cursor-crosshair" : ""}`}
		/>
	);
}
