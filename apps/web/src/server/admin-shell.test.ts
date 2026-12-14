import { describe, expect, it } from "@rstest/core";
import { NONCE_PLACEHOLDER } from "@/lib/nonce";
import { isAdminPath } from "./admin-paths";
import { createAdminShell, loadAdminShell } from "./admin-shell";
import { cspHeader } from "./csp";

// The shape of dist/admin/index.html: Rsbuild writes the placeholder on every
// script it injects (security.nonce in rsbuild.admin.config.ts).
const HTML = `<!doctype html><html lang="id"><head><title>Pengelola Situs</title><script defer src="/admin-app/js/lib-react.1.js" nonce="${NONCE_PLACEHOLDER}"></script><script defer src="/admin-app/js/index.2.js" nonce="${NONCE_PLACEHOLDER}"></script></head><body><div id="root"></div></body></html>`;

describe("admin shell", () => {
	it("admin paths are recognised", () => {
		for (const path of [
			"/admin",
			"/admin/",
			"/admin/situs/berita",
			"/admin/situs/berita/",
			"/masuk",
			"/masuk/",
			"/akses",
			"/akses/",
		]) {
			expect(isAdminPath(path), path).toBe(true);
		}
		for (const path of [
			"/",
			"/administrasi",
			"/admin-app/js/index.js",
			"/masukan",
			"/aksesibilitas",
			"/masuk/lain",
			"/akses/lain",
			"/berita/admin",
		]) {
			expect(isAdminPath(path), path).toBe(false);
		}
	});

	it("shell gets the nonce on every script and no-store", async () => {
		const shell = createAdminShell(HTML);
		const res = shell("n0nce==");
		expect(res.status).toBe(200);
		expect(res.headers.get("content-type")).toBe("text/html; charset=utf-8");
		expect(res.headers.get("cache-control")).toBe("no-store");
		const body = await res.text();
		expect(body).not.toContain(NONCE_PLACEHOLDER);
		const scripts = [...body.matchAll(/<script\b([^>]*)>/g)];
		expect(scripts).toHaveLength(2);
		for (const [, attrs] of scripts) {
			expect(attrs).toContain('nonce="n0nce=="');
		}
	});

	it("shell carries the CSP for its nonce", () => {
		const shell = createAdminShell(HTML);
		expect(shell("a").headers.get("content-security-policy")).toBe(
			cspHeader("a"),
		);
		expect(shell("b").headers.get("content-security-policy")).toBe(
			cspHeader("b"),
		);
	});

	it("a missing shell names its path and the fix", () => {
		const file = new URL("file:///nowhere/dist/admin/index.html");
		expect(() => loadAdminShell(file)).toThrow(
			"admin shell missing at /nowhere/dist/admin/index.html; run `bun run build`",
		);
	});
});
