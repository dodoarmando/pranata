import { expect, type Page, test } from "@playwright/test";
import { SEED_ADMIN_PASSWORD, SEED_ADMIN_USERNAME } from "./stack";

// The admin, /masuk and /akses are a client-only app (ADR 0010): the web
// server answers every address under them with one HTML shell, with a fresh
// nonce and never from the public HTML cache. Signs in as the seed's
// Administrator, which no other spec signs in as.

test.use({ viewport: { width: 1280, height: 800 } });

async function signIn(page: Page, from = "/masuk") {
	await page.goto(from);
	await page.getByLabel("Nama pengguna").fill(SEED_ADMIN_USERNAME);
	await page
		.getByLabel("Kata sandi", { exact: true })
		.fill(SEED_ADMIN_PASSWORD);
	await page.getByRole("button", { name: "Masuk", exact: true }).click();
}

test("admin deep link reloads into the app", async ({ page }) => {
	await signIn(page);
	await expect(page).toHaveURL(/\/admin$/);
	await page.goto("/admin/situs/berita");
	const heading = page.getByRole("heading", { name: "Berita", level: 1 });
	await expect(heading).toBeVisible();
	const res = await page.reload();
	expect(res?.status()).toBe(200);
	await expect(page).toHaveURL(/\/admin\/situs\/berita$/);
	await expect(heading).toBeVisible();
});

test("admin shell is never cached", async ({ request }) => {
	const nonces: string[] = [];
	for (const _ of [1, 2]) {
		const res = await request.get("/admin");
		expect(res.status()).toBe(200);
		const headers = res.headers();
		expect(headers["cache-control"]).toBe("no-store");
		expect(headers["x-cache"]).toBeUndefined();
		const n = /'nonce-([^']+)'/.exec(
			headers["content-security-policy"] ?? "",
		)?.[1];
		expect(n).toBeTruthy();
		const html = await res.text();
		const scripts = [...html.matchAll(/<script\b([^>]*)>/g)];
		expect(scripts.length).toBeGreaterThan(0);
		for (const [, attrs] of scripts) {
			expect(attrs).toContain(`nonce="${n}"`);
		}
		nonces.push(n ?? "");
	}
	expect(nonces[0]).not.toBe(nonces[1]);
});

test("unknown admin address shows the admin 404", async ({ page }) => {
	await signIn(page);
	await expect(page).toHaveURL(/\/admin$/);
	await page.goto("/admin/tidak-ada");
	const main = page.locator("#konten");
	await expect(main.getByText("Halaman tidak ditemukan")).toBeVisible();
	await expect(
		main.getByRole("link", { name: "Kembali ke dasbor" }),
	).toHaveAttribute("href", "/admin");
	// Inside the admin layout, whose top bar names the page, not the public site's.
	await expect(
		page.getByRole("heading", { level: 1, name: "Halaman tidak ditemukan" }),
	).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Buka atau tutup menu" }),
	).toBeVisible();
	await expect(page.locator(".site-skip, .site")).toHaveCount(0);
});

test("masuk keeps its redirect target", async ({ page }) => {
	await signIn(page, "/masuk?ke=%2Fadmin%2Fsitus");
	await expect(page).toHaveURL(/\/admin\/situs$/);
	await expect(
		page.getByRole("button", { name: "Buka atau tutup menu" }),
	).toBeVisible();
});
