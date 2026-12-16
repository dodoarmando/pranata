import { createRouter, lazyRouteComponent } from "@tanstack/react-router";
import { ErrorBlock } from "@/components/site/error-page";
import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { parsePlainSearch, stringifyPlainSearch } from "@/lib/plain-search";
import { routeTree } from "./routeTree.gen";

// The public site's router. The admin, /masuk and /akses are a separate app
// (src/admin-app, ADR 0010), so nothing of theirs reaches this entry chunk.
export function getRouter() {
	return createRouter({
		routeTree,
		scrollRestoration: true,
		// Fetch a route's lazy chunk and its loader data on hover or touch, so
		// the split loader costs no extra round trip on client navigation.
		defaultPreload: "intent",
		// Every route here is public (the admin is its own app, ADR 0010), and
		// public pages load as documents with server-only loaders. A link to
		// the address already open (an anchor such as /profil#visi-misi, or
		// the same link twice) matches the same route again; with the default
		// staleTime of 0 the router would reload its data on the client, and
		// the client loader (loadDocument) refuses to reload the page it is
		// on. The data rendered by the server stays fresh until the next
		// document load.
		defaultStaleTime: Number.POSITIVE_INFINITY,
		// Errors do not bubble to the root: every route without its own error
		// component shows the site's message in its place (the layouts set
		// their own).
		defaultErrorComponent: ErrorBlock,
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

declare module "@tanstack/react-router" {
	interface Register {
		router: ReturnType<typeof getRouter>;
	}
}
