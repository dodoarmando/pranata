import { defineConfig } from "@rsbuild/core";
import { pluginReact } from "@rsbuild/plugin-react";
import { tanstackStart } from "@tanstack/react-start/plugin/rsbuild";
import { mediaMiddleware } from "./dev-media";
import { isAdminPath } from "./src/server/admin-paths";

// Dev only: where the API writes Media Asset variants (`just dev` sets it).
const mediaDir = process.env.PRANATA_MEDIA_DIR;
// Dev only: the admin app's dev server (`bun run dev` starts both).
const ADMIN_DEV_URL = "http://localhost:3001";

export default defineConfig({
	server: {
		port: 3000,
		// Dev only: forward API calls to the Rust API, and the admin app's pages
		// and assets to its own dev server (rsbuild.admin.config.ts, ADR 0010).
		proxy: [
			{
				pathFilter: "/api",
				target: process.env.PRANATA_API_URL ?? "http://127.0.0.1:8080",
			},
			{
				pathFilter: (path) =>
					isAdminPath(path) || path.startsWith("/admin-app/"),
				target: ADMIN_DEV_URL,
			},
		],
		// Dev only: serve /media like Caddy does on an Installation.
		setup: ({ action, server }) => {
			if (action === "dev" && mediaDir) {
				server.middlewares.use("/media", mediaMiddleware(`${mediaDir}/public`));
			}
		},
	},
	resolve: { alias: { "@": "./src" } },
	// A small font would go into the stylesheet as a data: address, which the
	// CSP refuses: every font is a file of its own (D-36).
	output: { dataUriLimit: { font: 0 } },
	splitChunks: {
		cacheGroups: {
			// Leaflet and its stylesheet under one name, so the e2e sees, and can
			// block, the library itself and not only its stylesheet (D-57).
			leaflet: {
				test: /[\\/]node_modules[\\/]leaflet[\\/]/,
				name: "leaflet",
				chunks: "async",
				priority: 30,
			},
			// The public site's own shared modules (the lean controls, the icons,
			// site components and helpers) go into a chunk per set of chunks that
			// share them instead of a copy in each; unnamed, so a page loads only
			// what its own chunks share (D-08). The paths are public-only, so
			// admin pages never load these chunks. A shared set under 4 KB stays
			// a copy in each chunk: a chunk of its own costs a request and a
			// module wrapper, more than the copies (measured).
			siteShared: {
				test: /[\\/]src[\\/](components[\\/](ui[\\/]site\.tsx|site[\\/])|lib[\\/]site[\\/])/,
				chunks: "async",
				minChunks: 2,
				minSize: 4000,
				priority: 20,
				reuseExistingChunk: true,
			},
		},
	},
	plugins: [
		pluginReact(),
		tanstackStart({
			server: { entry: "./server/entry.ts" },
			// Each route's loader joins its component in one lazy chunk, so the
			// entry chunk keeps only route paths and shared options (D-08).
			router: {
				codeSplittingOptions: {
					defaultBehavior: [
						["loader", "component"],
						["errorComponent"],
						["notFoundComponent"],
					],
				},
			},
		}),
	],
});
