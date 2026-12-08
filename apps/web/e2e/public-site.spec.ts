import { expect, test } from "@playwright/test";
import { analyzeAxe } from "./axe";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844 unless it says otherwise.
const PHONE = { width: 390, height: 844 };
test.use({ viewport: PHONE });

// The seed sets the Village colour to #7a2e0e (e2e/seed/site-seed.ts).
const SEED_PRIMARY = "rgb(122, 46, 14)";

test("primary colour comes from settings", async ({ page }) => {
	await page.goto("/");
	const primary = await page
		.locator("div.site")
		.evaluate((el) => getComputedStyle(el).getPropertyValue("--primary"));
	expect(primary.trim()).toBe(SEED_PRIMARY);
});

test("no layanan desa button and no population menu", async ({ page }) => {
	// D-04: the seed has no service_url, and the site never offers population data.
	await page.goto("/");
	await expect(page.getByRole("link", { name: /Layanan Desa/i })).toHaveCount(
		0,
	);
	await expect(page.getByText(/Data Penduduk/i)).toHaveCount(0);
});

test("mobile menu opens, closes on escape and returns focus to its button", async ({
	page,
}) => {
	await page.goto("/", { waitUntil: "networkidle" });
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	await expect(menu).toBeHidden();

	await page.getByRole("button", { name: "Buka menu" }).click();
	const close = page.getByRole("button", { name: "Tutup menu" });
	await expect(close).toHaveAttribute("aria-expanded", "true");
	await expect(close).toHaveAttribute("aria-controls", "menu");
	await expect(menu).toBeVisible();
	expect(await page.evaluate(() => document.body.style.overflow)).toBe(
		"hidden",
	);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	await page.keyboard.press("Escape");
	await expect(menu).toBeHidden();
	const open = page.getByRole("button", { name: "Buka menu" });
	await expect(open).toBeFocused();
	await expect(open).toHaveAttribute("aria-expanded", "false");
	expect(await page.evaluate(() => document.body.style.overflow)).toBe("");
});

test.describe("desktop", () => {
	test.use({ viewport: { width: 1280, height: 800 } });

	test("desktop dropdowns are keyboard operable", async ({ page }) => {
		await page.goto("/", { waitUntil: "networkidle" });
		const menu = page.getByRole("navigation", { name: "Menu utama" });
		const profil = menu.locator("summary", { hasText: "Profil" });
		await expect(page.getByRole("button", { name: "Buka menu" })).toBeHidden();

		for (let i = 0; i < 10; i++) {
			await page.keyboard.press("Tab");
			if (await profil.evaluate((el) => el === document.activeElement)) break;
		}
		await expect(profil).toBeFocused();

		const first = menu.getByRole("link", { name: /^Profil Desa/ });
		await expect(first).toBeHidden();
		await page.keyboard.press("Enter");
		await expect(first).toBeVisible();
		await page.keyboard.press("Tab");
		await expect(first).toBeFocused();

		await page.keyboard.press("Escape");
		await expect(first).toBeHidden();
		await expect(profil).toBeFocused();

		// One group open at a time, and an outside click closes it.
		await page.keyboard.press("Enter");
		await expect(first).toBeVisible();
		await menu.locator("summary", { hasText: "Informasi" }).click();
		await expect(first).toBeHidden();
		const berita = menu.getByRole("link", { name: /^Berita/ });
		await expect(berita).toBeVisible();
		await page.getByRole("heading", { level: 1 }).click();
		await expect(berita).toBeHidden();
	});
});
