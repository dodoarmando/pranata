import { createRouter } from "@tanstack/react-router";
import { AdminNotFound } from "@/admin/not-found";
import { AdminRouteError } from "@/admin/route-error";
import { routeTree } from "@/admin-routeTree.gen";
import { parsePlainSearch, stringifyPlainSearch } from "@/lib/plain-search";

// The admin app's router: /admin, /masuk and /akses, rendered in the browser
// only (ADR 0010). The public site's router is src/router.tsx.
export function getAdminRouter() {
	return createRouter({
		routeTree,
		scrollRestoration: true,
		// Fetch a route's lazy chunk on hover or touch.
		defaultPreload: "intent",
		defaultErrorComponent: AdminRouteError,
		// An unknown address under /admin shows inside the admin layout.
		defaultNotFoundComponent: AdminNotFound,
		parseSearch: parsePlainSearch,
		stringifySearch: stringifyPlainSearch,
	});
}

declare module "@tanstack/react-router" {
	interface Register {
		router: ReturnType<typeof getAdminRouter>;
	}
}
