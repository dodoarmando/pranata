import { defineConfig } from "@rsbuild/core";
import { pluginReact } from "@rsbuild/plugin-react";
import { tanstackRouter } from "@tanstack/router-plugin/rspack";
import { NONCE_PLACEHOLDER } from "./src/lib/nonce";

// The admin, /masuk and /akses: a client-only app of its own (ADR 0010), so
// their growth never touches the public entry chunk (D-08). `bun run build`
// builds it after the public site; scripts/place-admin-assets.ts then copies
// dist/admin/admin-app/ into dist/client/, where the web server serves it as
// static files. dist/admin/index.html stays out of dist/client: the server
// answers admin addresses with it, with a fresh nonce and the CSP
// (src/server/admin-shell.ts).
export default defineConfig({
	source: { entry: { index: "./src/admin-app/main.tsx" } },
	html: { template: "./src/admin-app/index.html" },
	resolve: { alias: { "@": "./src" } },
	// Rsbuild writes this on every script it injects; the server swaps in the
	// response nonce, as it does for the public pages.
	security: { nonce: NONCE_PLACEHOLDER },
	// public/ belongs to the public site.
	server: { publicDir: false },
	dev: {
		// `bun run dev` serves this app on port 3001, behind the public dev
		// server's proxy (port 3000). That server has its own HMR socket, so
		// this one is reached directly.
		client: { port: 3001 },
		// Lazy compilation would call back to the page's origin, the public dev
		// server; the whole admin compiles up front instead.
		lazyCompilation: false,
	},
	output: {
		// Every file sits under admin-app/, so one directory holds the whole app
		// next to the public site's assets/ and the URLs carry the same prefix.
		assetPrefix: "/",
		distPath: {
			root: "dist/admin",
			js: "admin-app/js",
			css: "admin-app/css",
			font: "admin-app/font",
			image: "admin-app/image",
			media: "admin-app/media",
			svg: "admin-app/image",
			wasm: "admin-app/wasm",
			assets: "admin-app/assets",
		},
	},
	plugins: [pluginReact()],
	tools: {
		rspack: {
			// Dev only: hot updates under admin-app/ too, so the public dev
			// server's proxy forwards them here.
			output: {
				hotUpdateChunkFilename: "admin-app/hot/[id].[fullhash].hot-update.js",
				hotUpdateMainFilename:
					"admin-app/hot/[runtime].[fullhash].hot-update.json",
			},
			plugins: [
				tanstackRouter({
					target: "react",
					autoCodeSplitting: true,
					routesDirectory: "./src/admin-routes",
					generatedRouteTree: "./src/admin-routeTree.gen.ts",
				}),
			],
		},
	},
});
