import { type ComponentType, useEffect, useRef, useState } from "react";
import type { PublicVillageMap } from "@/api/public/model";
import { IconPin } from "@/components/site/icons/pin";
import { SiteButton } from "@/components/ui/site";
import type { VillageMap } from "@/components/village-map";
import { loadLeaflet } from "@/lib/leaflet";
import { coordinates } from "@/lib/site/coordinates";
import { textFromHtml } from "@/lib/site/seo";

type Loaded = {
	MapView: ComponentType<Parameters<typeof VillageMap>[0]>;
	data: PublicVillageMap;
};

// Leaflet's component, Leaflet itself and the full map data, boundary
// included: loader data never carries the boundary, which can be megabytes of
// GeoJSON. The API client loads here too, as the page itself fetches nothing
// in the browser. It fails when any of them does: the component alone would
// draw an empty box.
const loadMap = (): Promise<Loaded> =>
	Promise.all([
		import(/* webpackChunkName: "village-map" */ "@/components/village-map"),
		import("@/api/public/client").then((client) =>
			client.getPublicVillageMap(),
		),
		loadLeaflet(),
	]).then(([module, data]) => ({ MapView: module.VillageMap, data }));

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
	const message = useRef<HTMLParagraphElement>(null);
	// 0 until a scroll or a tap starts the load, then one more per retry.
	const [attempt, setAttempt] = useState(0);
	// Whether the visitor asked for the map by a tap: only then may focus move.
	const [asked, setAsked] = useState(false);
	const [loaded, setLoaded] = useState<Loaded | null>(null);
	const [failed, setFailed] = useState(false);

	useEffect(() => {
		const node = box.current;
		if (tapOnly || !node || typeof IntersectionObserver === "undefined") return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) {
					observer.disconnect();
					setAttempt((count) => count || 1);
				}
			},
			{ rootMargin: "200px" },
		);
		observer.observe(node);
		return () => observer.disconnect();
	}, [tapOnly]);

	useEffect(() => {
		if (!attempt) return;
		let live = true;
		loadMap().then(
			(result) => live && setLoaded(result),
			() => live && setFailed(true),
		);
		return () => {
			live = false;
		};
	}, [attempt]);

	// A tap removed the button: keep the keyboard on the map instead (Leaflet
	// later puts the map in the tab order).
	useEffect(() => {
		const node = box.current?.querySelector("section");
		if (!loaded || !asked || !node) return;
		node.tabIndex = -1;
		node.focus();
	}, [loaded, asked]);

	// A failed load tells the visitor who asked for it; the retry button is
	// the next tab stop.
	useEffect(() => {
		if (failed && asked) message.current?.focus();
	}, [failed, asked]);

	const ask = () => {
		setAsked(true);
		setFailed(false);
		setAttempt((count) => (failed ? count + 1 : count || 1));
	};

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
	const busy = attempt > 0 && !failed;
	return (
		<div ref={box} className="home-map">
			<p>
				<IconPin />
				{office
					? `Kantor desa: ${coordinates(office.latitude, office.longitude)}`
					: label}
			</p>
			{/* In the page from the start, so a screen reader hears it fill. Where
			focus moves to it, the live region stays quiet: not read twice. */}
			<p
				ref={message}
				role="status"
				aria-live={asked ? "off" : undefined}
				// Kept through a retry: the message may still hold the focus.
				tabIndex={asked ? -1 : undefined}
				className="empty:sr-only"
			>
				{failed ? "Peta gagal dimuat." : null}
			</p>
			{/* One button through every state, so a retry keeps the focus. */}
			{/* Busy sits here, never around the live region, which a screen reader
			may hold back while an ancestor is busy. */}
			<SiteButton
				variant="outline"
				className="site-btn-outline"
				aria-busy={busy || undefined}
				onClick={ask}
			>
				{failed || attempt > 1 ? "Coba lagi" : "Tampilkan peta interaktif"}
			</SiteButton>
			<small>{textFromHtml(tile.attribution)}</small>
		</div>
	);
}
