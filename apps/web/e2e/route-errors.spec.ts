import { expect, test } from "@playwright/test";
import { analyzeAxe } from "./axe";

test.use({ viewport: { width: 390, height: 844 } });

const SORRY = "Maaf, halaman ini sedang tidak dapat dimuat.";

// The API refuses an APBDes or document year out of range (422); the page reads
// that as "no data", not as a failure. A page whose own loader fails is covered
// in ssr-smoke.test.ts.
for (const [path, empty] of [
	["/apbdes", "APBDes belum diterbitkan."],
	["/dokumen", "Belum ada dokumen."],
] as const) {
	test(`a year out of range on ${path} shows no data`, async ({ page }) => {
		for (const year of ["0000", "9999"]) {
			const res = await page.goto(`${path}?tahun=${year}`);
			expect(res?.status()).toBe(200);
			await expect(page.getByText(empty)).toBeVisible();
			await expect(page.getByText(SORRY)).toHaveCount(0);
			expect((await analyzeAxe(page)).violations).toEqual([]);
		}
	});
}

// The API lists no years with a refusal, so the page has to offer the way back
// to every year itself.
test("a document year out of range links back to all years", async ({
	page,
}) => {
	await page.goto("/dokumen?tahun=9999");
	await page.getByRole("link", { name: "Semua tahun" }).click();
	await expect(page).toHaveURL(/\/dokumen$/);
	await expect(page.getByText("Belum ada dokumen.")).toHaveCount(0);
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
