// Public JavaScript budget (D-08), in two tiers:
// 1. the shared entry chunk every public page runs, at most 120 KB gzip (here);
// 2. each public route's whole first load, entry plus route chunks and
//    modulepreloads, at most 130 KB gzip (e2e/public-smoke.spec.ts).
module.exports = [
	{
		name: "public entry chunk",
		path: "dist/client/assets/js/index.*.js",
		gzip: true,
		limit: "120 KB",
	},
];
