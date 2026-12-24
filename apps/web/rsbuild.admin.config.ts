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
	server: {
		// Dev only: behind the public dev server's proxy (port 3000), which
		// forwards to this port (rsbuild.config.ts), so it must not drift.
		port: 3001,
		strictPort: true,
		// public/ belongs to the public site.
		publicDir: false,
	},
	dev: {
		// The public dev server has its own HMR socket, so this app's is
		// reached directly, on the port this server listens on.
		client: { port: "<port>" },
		// Lazy compilation would call back to the page's origin, the public dev
		// server; the whole admin compiles up front instead.
		lazyCompilation: false,
	},
	output: {
		// A small font would go into the stylesheet as a data: address, which
		// the CSP refuses: every font is a file of its own (D-36).
		dataUriLimit: { font: 0 },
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
