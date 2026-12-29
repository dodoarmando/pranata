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
// has to open and pass axe whatever they have written by then. The Baseline is
// still open here; population-locked.spec.ts opens what the lock brings.
const ALL_PERMISSIONS: Permission[] = [
	"village.manage",
	"content.write",
	"content.publish",
	"budget.manage",
	"resident.read",
	"resident.sensitive",
	"resident.write",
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
	const items = visibleNav(ALL_PERMISSIONS, "demo", false).flatMap(
		(group) => group.items,
	);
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

test("the menu is an accordion: one group open at a time, the current one first", async ({
	page,
}) => {
	const groups = visibleNav(ALL_PERMISSIONS, "demo", false);
	await page.goto("/admin/desa/peta");
	const menu = page.getByRole("navigation", { name: "Menu admin" });
	const group = (name: string) => menu.getByRole("button", { name });
	const link = (name: string) => menu.getByRole("link", { name, exact: true });

	// Whoever arrives through a link finds the open screen's group unfolded.
	await expect(group("Desa")).toHaveAttribute("aria-expanded", "true");
	await expect(link("Peta")).toHaveAttribute("aria-current", "page");
	await expect(link("Berita")).toHaveCount(0);

	// Opening one folds the other, and every item is behind some group.
	for (const { label, items } of groups) {
		if ((await group(label).getAttribute("aria-expanded")) === "false") {
			await group(label).click();
		}
		await expect(menu.locator('button[aria-expanded="true"]')).toHaveCount(1);
		for (const item of items) await expect(link(item.label)).toBeVisible();
	}
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// The whole menu fits a laptop's screen, whichever group is open.
	await group("Desa").click();
	await expect(link("Pengaturan desa")).toBeInViewport({ ratio: 1 });
	await expect(group("Sistem")).toBeInViewport({ ratio: 1 });

	// The keyboard opens and folds a group too.
	await group("Desa").press("Enter");
	await expect(group("Desa")).toHaveAttribute("aria-expanded", "false");
	await expect(link("Peta")).toHaveCount(0);
	await group("Konten situs").press("Space");
	await link("Agenda").press("Enter");
	await expect(page).toHaveURL(/\/admin\/situs\/agenda$/);
	await expect(group("Konten situs")).toHaveAttribute("aria-expanded", "true");
});

test("minimised, the menu is a rail of groups that open beside it, and stays so", async ({
	page,
}) => {
	const groups = visibleNav(ALL_PERMISSIONS, "demo", false);
	await page.goto("/admin");
	const menu = page.getByRole("navigation", { name: "Menu admin" });
	const content = menu.getByRole("button", { name: "Konten situs" });
	await expect(content).toBeVisible();
	await page
		.getByRole("banner")
		.getByRole("button", { name: "Buka atau tutup menu" })
		.click();

	// As wide as an icon, yet every group is there with its name.
	await expect
		.poll(async () => (await menu.boundingBox())?.width)
		.toBeLessThan(60);
	for (const { label } of groups) {
		await expect(menu.getByRole("button", { name: label })).toHaveCount(1);
	}
	// No two of them look alike, the home screen's included.
	const icons = await menu
		.locator("svg")
		.evaluateAll((all) => all.map((icon) => icon.innerHTML));
	expect(icons).toHaveLength(groups.length + 1);
	expect(new Set(icons).size).toBe(icons.length);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	await page.reload();
	await expect(content).toBeVisible();
	expect((await menu.boundingBox())?.width).toBeLessThan(60);
	await content.press("Enter");
	const flyout = page.getByRole("menu");
	await expect(flyout.getByText("Konten situs")).toBeVisible();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await flyout.getByRole("menuitem", { name: "Berita" }).click();
	await expect(page).toHaveURL(/\/admin\/situs\/berita$/);

	// Ctrl+B is the other way to open it again, and that is remembered too.
	await page.keyboard.press("Control+b");
	await expect
		.poll(async () => (await menu.boundingBox())?.width)
		.toBeGreaterThan(200);
	await page.reload();
	await expect(
		menu.getByRole("link", { name: "Berita", exact: true }),
	).toBeVisible();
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
		const items = visibleNav(ALL_PERMISSIONS, "demo", false).flatMap(
			(group) => group.items,
		);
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
