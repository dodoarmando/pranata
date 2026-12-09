// The public site navigates by document loads: every public link is a plain
// <a>, so each page comes from the server (and its HTML cache), and public
// loaders run on the server only. Their client side is a safety net for a
// client-side navigation into a public route: load that page as a document.
export function loadDocument(href: string): Promise<never> {
	window.location.assign(href);
	return new Promise<never>(() => {});
}
