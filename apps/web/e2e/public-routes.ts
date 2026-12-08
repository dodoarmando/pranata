import { VILLAGE_HEADING } from "./stack";

export type PublicRoute = {
	path: string;
	heading: string | RegExp;
	// Body text that must be in the server-rendered HTML (D-11).
	text?: string;
};

// Every public route the smoke spec gates. Each public-site task appends its
// routes here, so a new page cannot skip the budget, axe or no-JS checks.
export function publicRoutes(): PublicRoute[] {
	return [{ path: "/", heading: VILLAGE_HEADING }];
}
