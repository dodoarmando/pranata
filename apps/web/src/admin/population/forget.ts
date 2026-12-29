import type { Query, QueryClient } from "@tanstack/react-query";

// What the browser tab remembers about residents, and how it forgets it
// (D-70): the next User of the tab must find nothing.

const PREFIX = "/api/admin/population/";
// Opening a Family's form leaves an Audit Entry, so it is never read again by
// itself; the lists never change.
const READ_ONCE = /\/(?:lists|reveal)$/;
/** In the key of what a form holds on to: only the form reads it again. */
export const PINNED = "form";

const clients = new Set<QueryClient>();
const cleanUps = new Set<() => void>();

function pathOf(query: Query): string {
	const [path] = query.queryKey;
	return typeof path === "string" ? path : "";
}

// Every population screen names the client that caches its answers.
export function rememberClient(client: QueryClient): void {
	clients.add(client);
}

/** Runs `cleanUp` whenever residents are forgotten, for what a module keeps. */
export function onForget(cleanUp: () => void): void {
	cleanUps.add(cleanUp);
}

/** Forgets everything about residents: on signing out, and before signing in. */
export function forgetPopulation(): void {
	for (const client of clients) {
		client.removeQueries({
			predicate: (query) => pathOf(query).startsWith(PREFIX),
		});
		// A finished save keeps the Family it sent.
		client.getMutationCache().clear();
	}
	clients.clear();
	for (const cleanUp of cleanUps) cleanUp();
}

/** Reads the screens' data about residents again, after a change. */
export function refreshPopulation(client: QueryClient): void {
	void client.invalidateQueries({
		predicate: (query) => {
			const path = pathOf(query);
			return (
				path.startsWith(PREFIX) &&
				!READ_ONCE.test(path) &&
				!query.queryKey.includes(PINNED)
			);
		},
	});
}
