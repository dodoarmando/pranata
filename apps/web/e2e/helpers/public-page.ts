import https from "node:https";
import { expect, test } from "@playwright/test";
import { analyzeAxe } from "../axe";
import type { PublicRoute } from "../public-routes";
import { ORIGIN } from "../stack";

// D-06: the public site is built for a phone first, so a spec that runs these
// checks sets this viewport with `test.use({ viewport: PHONE })`.
export const PHONE = { width: 390, height: 844 };

// The second budget tier (D-08): everything a public route's first load runs,
// the entry chunk (gated at 120 KB by .size-limit.cjs) plus the route's own
// chunks. size-limit counts 1 KB as 1000 bytes; this uses the same unit.
const ROUTE_JS_BUDGET_BYTES = 135_000;

// Bytes on the wire for a gzip-capable client (the budget is stated in gzip).
function gzipBytes(url: string): Promise<number> {
	return new Promise((resolve, reject) => {
		https
			.get(
				url,
				{ rejectUnauthorized: false, headers: { "accept-encoding": "gzip" } },
				(res) => {
					if (res.headers["content-encoding"] !== "gzip") {
						reject(new Error(`${url} was not gzip encoded`));
						return;
					}
					let size = 0;
					res.on("data", (chunk: Buffer) => {
						size += chunk.length;
					});
					res.on("end", () => resolve(size));
				},
			)
			.on("error", reject);
	});
}

/** The four tests every public page passes. */
export function publicPageChecks(route: PublicRoute): void {
	const { path, heading, text } = route;

	test(`smoke ${path}`, async ({ page }) => {
		const errors: string[] = [];
		page.on("console", (message) => {
			if (message.type() === "error") errors.push(message.text());
		});
		const res = await page.goto(path, { waitUntil: "networkidle" });
		expect(res?.status()).toBe(200);
		await expect(page.getByRole("heading", { level: 1 })).toHaveText(heading);
		await expect(page.locator('meta[property="og:url"]')).toHaveAttribute(
			"content",
			`${ORIGIN}${path}`,
		);
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
		// Nothing makes the page scroll sideways on a phone.
		const spare = await page.evaluate(
			() =>
				document.documentElement.clientWidth -
				document.documentElement.scrollWidth,
		);
		expect(spare).toBeGreaterThanOrEqual(0);
		// Among them what the CSP refused, such as a font.
		expect(errors).toEqual([]);
	});

	test(`${path} renders without javascript`, async ({ browser }) => {
		const context = await browser.newContext({
			javaScriptEnabled: false,
			ignoreHTTPSErrors: true,
			viewport: PHONE,
		});
		const page = await context.newPage();
		await page.goto(`${ORIGIN}${path}`);
		await expect(page.getByRole("heading", { level: 1 })).toHaveText(heading);
		if (text) await expect(page.getByText(text)).toBeVisible();
		await context.close();
	});

	test(`${path} stays within the js budget`, async ({ page }) => {
		const scripts = new Set<string>();
		page.on("response", (res) => {
			if (res.request().resourceType() === "script") scripts.add(res.url());
		});
		await page.goto(path, { waitUntil: "networkidle" });
		expect(scripts.size).toBeGreaterThan(0);
		let total = 0;
		for (const url of scripts) total += await gzipBytes(url);
		const preloads = await page.locator('link[rel="modulepreload"]').count();
		console.log(
			`public js ${path}: ${total} bytes gzip in ${scripts.size} files (${preloads} modulepreload)`,
		);
		expect(total).toBeLessThanOrEqual(ROUTE_JS_BUDGET_BYTES);
	});

	test(`${path} makes no third-party requests`, async ({ page }) => {
		const urls: string[] = [];
		page.on("request", (req) => urls.push(req.url()));
		await page.goto(path, { waitUntil: "networkidle" });
		const foreign = urls.filter(
			(url) => !url.startsWith("data:") && new URL(url).origin !== ORIGIN,
		);
		expect(foreign).toEqual([]);
		expect(urls.length).toBeGreaterThan(1);
	});
}
