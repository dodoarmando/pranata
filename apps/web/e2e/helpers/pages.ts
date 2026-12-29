// What the specs of several screens do on a page.
import { expect, type Page } from "@playwright/test";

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
