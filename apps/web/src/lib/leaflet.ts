// Leaflet and its stylesheet, loaded on demand, so no route's initial bundle
// carries them (D-08, D-57). Both share the chunk named "leaflet", which the
// public e2e matches. A load that failed is asked for again on the next call.
export function loadLeaflet(): Promise<typeof import("leaflet")> {
	return Promise.all([
		import(/* webpackChunkName: "leaflet" */ "leaflet"),
		import(/* webpackChunkName: "leaflet" */ "leaflet/dist/leaflet.css"),
	]).then(([module]) => module.default ?? module);
}
