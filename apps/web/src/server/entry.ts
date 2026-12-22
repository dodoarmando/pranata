import handler, { createServerEntry } from "@tanstack/react-start/server-entry";
import { siteOrigin } from "@/lib/site/origin";
import { loadAdminShell } from "./admin-shell";
import { createHandler } from "./handler";
import { createHtmlCache } from "./html-cache";

type StartOptions = Parameters<typeof handler.fetch>[1];

// Fail at start, not on the first page: throws when PRANATA_PUBLIC_ORIGIN is
// not set, and srvx then exits with code 1.
siteOrigin();

// The admin app's HTML from its own build (rsbuild.admin.config.ts), next to
// this bundle: dist/server/index.js → dist/admin/index.html. Read once at
// start. The dev server proxies admin addresses to the admin dev server
// (rsbuild.config.ts), so dev never reaches the shell.
const adminShell = import.meta.env.DEV
	? () => new Response("Not found", { status: 404 })
	: loadAdminShell(
			// Not an asset of this bundle: read at run time from beside it.
			new URL(/* webpackIgnore: true */ "../admin/index.html", import.meta.url),
		);

// One handler for the process lifetime: the cache and single-flight map are shared.
const handle = createHandler<StartOptions>({
	cache: createHtmlCache({ max: 500, ttlMs: 300_000, staleMs: 86_400_000 }),
	purgeToken: process.env.PRANATA_PURGE_TOKEN ?? "",
	adminShell,
	render: async (request, opts) => handler.fetch(request, opts),
});

export default createServerEntry({
	fetch(request, opts) {
		return handle(request, opts);
	},
});
