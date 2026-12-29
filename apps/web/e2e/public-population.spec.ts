import { expect, test } from "@playwright/test";
import type { FamilyPage, ResidentPage } from "../src/api/generated/model";
import {
	getSearchFamiliesUrl,
	getSearchResidentsUrl,
} from "../src/api/generated/population/population";
import { ANONYMOUS, arrange, sessionFile } from "./helpers/arrange";
import { PHONE, publicPageChecks } from "./helpers/public-page";

// The public figures (D-89), after population-locked.spec.ts has locked the
// Baseline for good. public-smoke.spec.ts runs before the lock, when there is
// neither the page nor the home page's section.
test.use({ viewport: PHONE });

publicPageChecks({
	path: "/penduduk",
	heading: "Data Penduduk",
	text: "Cara membaca angka",
});
// Once more, now with its section. The admin specs have changed the hero, so
// any heading does.
publicPageChecks({
	path: "/",
	heading: /\S/,
	text: "Data penduduk lengkap",
});

// A figure as a visitor reads it: a 0, a number from 5, or words for the rest.
const SHOWN =
	/^(0|[5-9]|[1-9]\d{1,2}|[1-9]\d{0,2}(\.\d{3})+|kurang dari 5|5 atau lebih|tidak ditampilkan)$/;

test("every figure of the page is a 0, at least 5, or in words", async ({
	page,
}) => {
	await page.goto("/penduduk");
	const totals = page.locator(".site-totals dd");
	const cells = page.locator(".site-figure-table td");
	const bars = page.locator(".site-figure-bars b");
	await expect(totals).toHaveCount(4);
	await expect(cells.first()).toBeVisible();
	// At least the five age bands.
	await expect(bars.nth(4)).toBeVisible();
	for (const figures of [totals, cells, bars]) {
		for (const figure of await figures.allTextContents()) {
			expect(figure).toMatch(SHOWN);
		}
	}
});

// The HTML carries the loader's data too, which holds more than is drawn if
// anything more is sent to the web.
test.describe("the HTML of the pages with figures", () => {
	test.use({ storageState: sessionFile("village") });

	for (const path of ["/penduduk", "/"]) {
		test(`${path} holds no id of a person and no small figure`, async ({
			page,
			browser,
		}) => {
			const api = await arrange(page.request);
			const { residents } = await api.post<ResidentPage>(
				getSearchResidentsUrl(),
				{ filter: {} },
			);
			const { families } = await api.post<FamilyPage>(getSearchFamiliesUrl(), {
				filter: {},
			});
			expect(residents.length).toBeGreaterThan(0);
			expect(families.length).toBeGreaterThan(0);

			const visitor = await browser.newContext({ storageState: ANONYMOUS });
			const answer = await visitor.request.get(path);
			expect(answer.status()).toBe(200);
			const html = await answer.text();
			await visitor.close();

			// The figures are in it, written this way.
			expect(html).toMatch(/kind:"exact",count:\d/);
			for (const { id } of [...residents, ...families]) {
				expect(html).not.toContain(id);
			}
			// Not "resident" alone: a news title may say "President".
			expect(html).not.toMatch(/resident_id|family_id/i);
			// No hidden figure comes with its count, and no count is from 1 to 4.
			expect(html).not.toMatch(
				/\{[^{}]*(under_five|five_or_more|withheld)[^{}]*count[^{}]*\}/,
			);
			expect(html).not.toMatch(/kind:"exact",count:[1-4]\b/);
		});
	}
});
