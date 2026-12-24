import { expect, test } from "@playwright/test";
import { visibleNav } from "../src/admin/nav";
import type { Permission } from "../src/api/generated/model";
import { analyzeAxe } from "./axe";
import { sessionFile } from "./helpers/arrange";
import { SEED } from "./seed/site-seed";

// Every item of the admin menu opens its screen and passes axe (D-03, D-09).
// The menu is read from `NAV`, so an item added later is covered without
// editing this file. The Administrator holds every Permission.
//
// It runs beside the other admin specs: every screen it opens only reads, and
// has to open and pass axe whatever they have written by then.
const ALL_PERMISSIONS: Permission[] = [
	"village.manage",
	"content.write",
	"content.publish",
	"budget.manage",
	"audit.read",
	"user.manage",
	"role.manage",
];

test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("profile"),
});

test("every menu item opens its screen without axe violations", async ({
	page,
}) => {
	const items = visibleNav(ALL_PERMISSIONS).flatMap((group) => group.items);
	expect(items.length).toBeGreaterThan(0);
	const errors: string[] = [];
	page.on("console", (message) => {
		// The map's tiles are another host's, which a test must not depend on.
		if (message.type() === "error" && !/tile/.test(message.location().url)) {
			errors.push(`${page.url()}: ${message.text()}`);
		}
	});
	for (const item of items) {
		await page.goto(item.to);
		await expect(
			page.getByRole("heading", { level: 1, name: item.label }),
			item.to,
		).toBeVisible();
		// The screen has loaded: no skeleton or spinner is left.
		await expect(page.locator('[data-slot="skeleton"]'), item.to).toHaveCount(
			0,
		);
		expect((await analyzeAxe(page)).violations, item.to).toEqual([]);
	}
	// Among them what the CSP refused, such as a font.
	expect(errors).toEqual([]);
});

test("minimised, the menu is a rail of icons that name themselves, and stays so", async ({
	page,
}) => {
	await page.goto("/admin");
	const menu = page.getByRole("navigation", { name: "Menu admin" });
	const news = menu.getByRole("link", { name: "Berita", exact: true });
	await expect(news).toBeVisible();
	await page
		.getByRole("banner")
		.getByRole("button", { name: "Buka atau tutup menu" })
		.click();

	// As wide as an icon, yet every item is there with its name.
	await expect
		.poll(async () => (await menu.boundingBox())?.width)
		.toBeLessThan(60);
	const items = visibleNav(ALL_PERMISSIONS).flatMap((group) => group.items);
	for (const item of items) {
		await expect(
			menu.getByRole("link", { name: item.label, exact: true }),
		).toHaveCount(1);
	}
	// No two items look alike.
	const icons = await menu
		.locator("a svg")
		.evaluateAll((all) => all.map((icon) => icon.innerHTML));
	expect(icons).toHaveLength(items.length + 1);
	expect(new Set(icons).size).toBe(icons.length);

	await news.hover();
	await expect(page.locator('[data-slot="tooltip-content"]')).toHaveText(
		"Berita",
	);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	await page.reload();
	await expect(news).toBeVisible();
	expect((await menu.boundingBox())?.width).toBeLessThan(60);
	await news.click();
	await expect(page).toHaveURL(/\/admin\/situs\/berita$/);

	// Ctrl+B is the other way to open it again, and that is remembered too.
	await page.keyboard.press("Control+b");
	await expect
		.poll(async () => (await menu.boundingBox())?.width)
		.toBeGreaterThan(200);
	await page.reload();
	await expect(news).toBeVisible();
	expect((await menu.boundingBox())?.width).toBeGreaterThan(200);
});

test("the skip link is first and moves past the menu", async ({ page }) => {
	await page.goto("/admin/situs/berita");
	await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
	await page.keyboard.press("Tab");
	const skip = page.getByRole("link", { name: "Langsung ke konten" });
	await expect(skip).toBeFocused();
	await expect(skip).toBeInViewport();
	await page.keyboard.press("Enter");
	await expect(page.locator("#konten")).toBeFocused();
});

test("the top bar leads back up and out to the site", async ({ page }) => {
	await page.goto("/admin/situs/berita/baru");
	const trail = page.getByRole("navigation", { name: "Breadcrumb" });
	await expect(trail).toContainText("Konten situs");
	await expect(trail.getByText("Baru")).toHaveAttribute("aria-current", "page");
	const site = page.getByRole("link", { name: "Lihat situs" });
	await expect(site).toHaveAttribute("href", "/berita");
	await trail.getByRole("link", { name: "Berita" }).click();
	await expect(page).toHaveURL(/\/admin\/situs\/berita$/);
	await page.goto("/admin/desa/perangkat");
	await expect(site).toHaveAttribute("href", "/pemerintahan");
});

test.describe("on a phone", () => {
	test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

	test("the menu closes once an item is chosen", async ({ page }) => {
		await page.goto("/admin");
		await page.getByRole("button", { name: "Buka atau tutup menu" }).click();
		const sheet = page.getByRole("dialog");
		await expect(sheet).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);
		await sheet.getByRole("link", { name: "Pengumuman" }).click();
		await expect(page).toHaveURL(/\/admin\/situs\/pengumuman$/);
		await expect(sheet).toHaveCount(0);
		await expect(
			page.getByRole("heading", { level: 1, name: "Pengumuman" }),
		).toBeVisible();
	});

	test("no screen scrolls sideways", async ({ page }) => {
		const items = visibleNav(ALL_PERMISSIONS).flatMap((group) => group.items);
		for (const path of ["/admin", ...items.map((item) => item.to)]) {
			await page.goto(path);
			await expect(page.getByRole("heading", { level: 1 }), path).toBeVisible();
			await expect(page.locator('[data-slot="skeleton"]'), path).toHaveCount(0);
			const spare = await page.evaluate(
				() =>
					document.documentElement.clientWidth -
					document.documentElement.scrollWidth,
			);
			expect(spare, path).toBeGreaterThanOrEqual(0);
		}
	});

	test("a list shows the status and the menu of each item", async ({
		page,
	}) => {
		const title = SEED.news[0]?.title ?? "";
		await page.goto("/admin/situs/berita");
		await page.getByLabel("Cari judul").fill(title);
		const post = page.locator("#konten li").filter({ hasText: title });
		await expect(post.getByText("Terbit", { exact: true })).toBeInViewport({
			ratio: 1,
		});
		await expect(
			post.getByRole("button", { name: `Menu ${title}` }),
		).toBeInViewport({ ratio: 1 });
	});
});
