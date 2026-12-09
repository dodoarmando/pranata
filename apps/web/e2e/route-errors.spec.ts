import { expect, test } from "@playwright/test";
import { analyzeAxe } from "./axe";

test.use({ viewport: { width: 390, height: 844 } });

const SORRY = "Maaf, halaman ini sedang tidak dapat dimuat.";

// The layout loads but the page's own loader fails: the API refuses year 0
// (422), which the APBDes loader does not read as "no data". The error shows
// inside the layout, as the page's content: one main, one skip link, one
// header, and no axe violation. (Should that loader ever ignore odd years,
// this test needs another page whose loader fails on its own.)
test("a page that fails inside the layout renders as its content", async ({
	page,
}) => {
	const res = await page.goto("/apbdes?tahun=0000");
	expect(res?.status()).toBe(500);
	expect(res?.headers()["x-cache"]).not.toBe("HIT");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(SORRY);
	await expect(page.locator("main")).toHaveCount(1);
	await expect(page.locator("#konten")).toHaveCount(1);
	await expect(page.locator("header")).toHaveCount(1);
	await expect(
		page.getByRole("link", { name: "Langsung ke konten" }),
	).toHaveCount(1);
	// The menu is a closed drawer at this width, hidden from the role query.
	await expect(page.locator('nav[aria-label="Menu utama"]')).toHaveCount(1);
	await expect(page.getByRole("link", { name: "Muat ulang" })).toHaveAttribute(
		"href",
		"/apbdes?tahun=0000",
	);
	expect((await analyzeAxe(page)).violations).toEqual([]);
});

// The admin's own error screen, not the public site's: the session check
// fails with a server error (intercepted here, so no sign-in is spent).
test("admin shows its own error screen", async ({ page }) => {
	await page.route("**/api/auth/me", (route) =>
		route.fulfill({
			status: 500,
			contentType: "application/problem+json",
			body: JSON.stringify({ status: 500, title: "Internal Server Error" }),
		}),
	);
	await page.goto("/admin");
	await expect(page.getByRole("alert")).toContainText(
		"Terjadi kesalahan saat memuat halaman ini.",
	);
	await expect(page.getByText(SORRY)).toHaveCount(0);
	await expect(page.getByRole("button", { name: "Muat ulang" })).toBeVisible();
	await expect(page.locator(".site-skip, .site")).toHaveCount(0);
	expect((await analyzeAxe(page)).violations).toEqual([]);
});
