import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { cspHeader } from "./csp";

// The addresses of the admin app (ADR 0010): the admin itself, sign-in and the
// Access Link page. Anything below /admin is the admin router's to answer,
// its own 404 included.
const ADMIN_PATH = /^\/(?:admin(?:\/.*)?|masuk\/?|akses\/?)$/;

export function isAdminPath(pathname: string): boolean {
	return ADMIN_PATH.test(pathname);
}

// The admin app's HTML (dist/admin/index.html) carries the placeholder on every
// script Rsbuild injects (security.nonce). Each answer swaps in its own nonce,
// sends the same CSP as the public pages, and is never stored by anyone: the
// shell is the same for everyone, but its nonce must not be.
export function createAdminShell(html: string): (nonce: string) => Response {
	const parts = html.split(NONCE_PLACEHOLDER);
	return (nonce) =>
		new Response(parts.join(nonce), {
			status: 200,
			headers: {
				"content-type": "text/html; charset=utf-8",
				"cache-control": "no-store",
				"content-security-policy": cspHeader(nonce),
			},
		});
}
