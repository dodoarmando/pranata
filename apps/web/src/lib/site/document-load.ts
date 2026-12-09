// The public site navigates by document loads: every public link is a plain
// <a>, so each page comes from the server (and its HTML cache), and public
// loaders run on the server only. Their client side is a safety net for a
// client-side navigation into a public route: load that page as a document.

// What the client side reads from the loader's context.
export type DocumentTarget = { location: { href: string }; preload: boolean };

export async function loadDocument({
	location,
	preload,
}: DocumentTarget): Promise<never> {
	// The router preloads a route when a router link is hovered or touched;
	// that is not a click, so nothing loads.
	if (preload) throw new Error("A public page is not preloaded.");
	const target = new URL(location.href, window.location.href).href;
	// The client wants the data of the very page the server just rendered
	// (hydration did not match its match ids): a reload would bring the same
	// page and the same mismatch, forever. Show the error instead.
	if (target === window.location.href) {
		throw new Error("The page did not match its address.");
	}
	window.location.assign(target);
	return new Promise<never>(() => {});
}
