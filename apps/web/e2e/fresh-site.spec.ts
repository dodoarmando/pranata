import { expect, test } from "@playwright/test";
import { analyzeAxe } from "./axe";
import { NOINIT_ORIGIN, stackScript, VILLAGE_HEADING } from "./stack";

// The --no-init pod right after setup.spec.ts created its Village: nothing is
// written yet. The `fresh-site` project runs this file after every chromium
// spec, then takes the pod down (setup.spec.ts leaves it running for this).
test.use({ baseURL: NOINIT_ORIGIN, viewport: { width: 390, height: 844 } });

test.afterAll(() => {
	stackScript("down", true);
});

test("fresh site shows only the hero and no population or service button", async ({
	page,
}) => {
	// D-58: empty sections are hidden, and the fixed tiles always show; D-04:
	// no service button without a service address, and no population data.
	const res = await page.goto("/", { waitUntil: "networkidle" });
	expect(res?.status()).toBe(200);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		VILLAGE_HEADING,
	);
	await expect(page.locator("main section h2")).toHaveText(["Akses cepat"]);
	await expect(page.getByRole("link", { name: /Layanan Desa/i })).toHaveCount(
		0,
	);
	await expect(page.getByText(/Data Penduduk/i)).toHaveCount(0);
	expect((await analyzeAxe(page)).violations).toEqual([]);
});
