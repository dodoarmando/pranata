import { readFileSync } from "node:fs";
import handler, { createServerEntry } from "@tanstack/react-start/server-entry";
import { createAdminShell } from "./admin-shell";
import { createHandler } from "./handler";
import { createHtmlCache } from "./html-cache";

type StartOptions = Parameters<typeof handler.fetch>[1];

// The admin app's HTML from its own build (rsbuild.admin.config.ts), relative
// to the working directory (/app in the image). Read once at start, so a
// missing file stops the server here rather than at a staff member's first
// visit. The dev server proxies admin addresses to the admin dev server
// (rsbuild.config.ts), so dev never reaches the shell.
const adminShell = import.meta.env.DEV
	? () => new Response("Not found", { status: 404 })
	: createAdminShell(readFileSync("dist/admin/index.html", "utf8"));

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
