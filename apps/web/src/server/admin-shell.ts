import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { cspHeader } from "./csp";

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

// Reads the shell once, at start: a missing file stops the server there with
// the cause, rather than failing a staff member's first visit.
export function loadAdminShell(file: URL): (nonce: string) => Response {
	if (!existsSync(file)) {
		throw new Error(
			`admin shell missing at ${fileURLToPath(file)}; run \`bun run build\``,
		);
	}
	return createAdminShell(readFileSync(file, "utf8"));
}
