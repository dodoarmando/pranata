import { expect, test } from "@playwright/test";
import { visibleNav } from "../src/admin/nav";
import type { Permission } from "../src/api/generated/model";
import { analyzeAxe } from "./axe";
import { sessionFile } from "./helpers/arrange";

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
