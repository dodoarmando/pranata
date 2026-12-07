// The `tab` an address may carry to open a list on a tab, as the dashboard's
// links do. Routes of lists give it to `validateSearch`; it lives apart from
// the list screen so a route file does not pull the screen into the entry
// chunk.
export function tabSearch(search: Record<string, unknown>): { tab?: string } {
	return typeof search.tab === "string" ? { tab: search.tab } : {};
}
