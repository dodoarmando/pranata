import {
	createRouter,
	lazyRouteComponent,
	useLocation,
} from "@tanstack/react-router";
import { ErrorBlock } from "@/components/site/error-page";
import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { parsePlainSearch, stringifyPlainSearch } from "@/lib/plain-search";
import { routeTree } from "./routeTree.gen";

export function getRouter() {
	return createRouter({
		routeTree,
		scrollRestoration: true,
		// Fetch a route's lazy chunk and its loader data on hover or touch, so
		// the split loader costs no extra round trip on client navigation.
		defaultPreload: "intent",
		// Errors do not bubble to the root: every route without its own error
		// component shows this one in its place (the layouts set their own).
		defaultErrorComponent: RouteError,
		// Public addresses get the 404 inside the site layout (routes/_site/$.tsx);
		// this covers a not-found raised outside it. Loaded on demand, so the
		// rare case costs the entry chunk nothing (D-08).
		defaultNotFoundComponent: lazyRouteComponent(
			() => import("@/components/site/not-found"),
			"NotFound",
		),
		parseSearch: parsePlainSearch,
		stringifySearch: stringifyPlainSearch,
		// The server entry swaps this token for a per-response nonce (see server/handler.ts).
		ssr:
			typeof window === "undefined" ? { nonce: NONCE_PLACEHOLDER } : undefined,
	});
}

// The admin's error screen, loaded on demand so the public entry chunk
// carries only this reference (D-08).
const AdminRouteError = lazyRouteComponent(
	() => import("@/admin/route-error"),
	"AdminRouteError",
);

// A failed route under /admin gets the admin's screen; a failed public page
// gets the site's message inside the layout it sits in.
function RouteError() {
	const admin = useLocation({
		select: (location) => location.pathname.startsWith("/admin"),
	});
	return admin ? <AdminRouteError /> : <ErrorBlock />;
}

declare module "@tanstack/react-router" {
	interface Register {
		router: ReturnType<typeof getRouter>;
	}
}
