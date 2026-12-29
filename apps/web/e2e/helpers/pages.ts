// What the specs of several screens do on a page.
import { expect, type Page, type Route } from "@playwright/test";
import type { SessionInfo } from "../../src/api/generated/model";
import { analyzeAxe } from "../axe";

// The API as after ten minutes without the password, once.
export const requireSudoOnce = (page: Page, url: string) =>
	page.route(
		`**${url}`,
		(route) =>
			route.fulfill({
				status: 403,
				contentType: "application/problem+json",
				body: JSON.stringify({
					type: "about:blank",
					title: "Forbidden",
					status: 403,
					code: "sudo_required",
				}),
			}),
		{ times: 1 },
	);

// The API refusing a request, at a field of the form when one is named.
export const refuse = (
	route: Route,
	status: number,
	code: string,
	field?: string,
) =>
	route.fulfill({
		status,
		contentType: "application/problem+json",
		body: JSON.stringify({
			type: "about:blank",
			title: "",
			status,
			code: field ? "validation_failed" : code,
			...(field && { errors: [{ field, code }] }),
		}),
	});

// What a press of "Siapkan PDF" sent, once a PDF came back.
export async function printed(
	page: Page,
	url: string,
	press: () => Promise<void>,
) {
	const answered = page.waitForResponse(
		(response) => response.url().endsWith(url) && response.status() === 200,
	);
	await press();
	const response = await answered;
	expect(response.headers()["content-type"]).toBe("application/pdf");
	return response.request().postDataJSON() as Record<string, unknown>;
}

// The API's own answer is tested there; another User would be one more sign-in
// than a run has.
export const onlyReading = (page: Page) =>
	page.route("**/api/auth/me", async (route) => {
		const response = await route.fetch();
		const json = (await response.json()) as SessionInfo;
		json.user.permissions = ["resident.read"];
		await route.fulfill({ response, json });
	});

// No screen that is not there yet comes until `release`, as on a slow line.
export async function holdScreens(page: Page) {
	let release = () => {};
	const held = new Promise<void>((resolve) => {
		release = resolve;
	});
	await page.route("**/admin-app/js/async/**", async (route) => {
		await held;
		await route.continue();
	});
	return { release };
}

// Nothing for axe to find, and nothing to scroll sideways, also on a phone.
export async function passes(page: Page, what: string): Promise<void> {
	await expect(page.locator('[data-slot="skeleton"]')).toHaveCount(0);
	expect((await analyzeAxe(page)).violations, what).toEqual([]);
	for (const width of [1280, 360]) {
		await page.setViewportSize({ width, height: 800 });
		const sideways = await page.evaluate(
			() =>
				document.documentElement.scrollWidth -
				document.documentElement.clientWidth,
		);
		expect(sideways, `${what} at ${width} px`).toBeLessThanOrEqual(0);
	}
	expect((await analyzeAxe(page)).violations, `${what}, phone`).toEqual([]);
	await page.setViewportSize({ width: 1280, height: 800 });
}
