import { expect, test } from "@playwright/test";
import { visibleNav } from "../src/admin/nav";
import type { Permission } from "../src/api/generated/model";
import { analyzeAxe } from "./axe";
import { ADMIN_PASSWORD, ADMIN_USERNAME } from "./stack";

// Every item of the admin menu opens its screen and passes axe (D-03, D-09).
// The menu is read from `NAV`, so an item added later is covered without
// editing this file. The Administrator holds every Permission.
const ALL_PERMISSIONS: Permission[] = [
	"village.manage",
	"content.write",
	"content.publish",
	"budget.manage",
	"audit.read",
	"user.manage",
	"role.manage",
];

test.use({ viewport: { width: 1280, height: 800 } });

test("every menu item opens its screen without axe violations", async ({
	page,
}) => {
	await page.goto("/masuk");
	await page.getByLabel("Nama pengguna").fill(ADMIN_USERNAME);
	await page.getByLabel("Kata sandi", { exact: true }).fill(ADMIN_PASSWORD);
	await page.getByRole("button", { name: "Masuk", exact: true }).click();
	await expect(page).toHaveURL(/\/admin$/);

	const items = visibleNav(ALL_PERMISSIONS).flatMap((group) => group.items);
	expect(items.length).toBeGreaterThan(0);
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
});
