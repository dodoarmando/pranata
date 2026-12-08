import { expect, test } from "@playwright/test";
import type { PublicNewsLookup } from "../src/api/public/model";
import { analyzeAxe } from "./axe";
import { SEED } from "./seed/site-seed";
import { ORIGIN, OVERVIEW_TEXT, siteSeed, VILLAGE_HEADING } from "./stack";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844.
const PHONE = { width: 390, height: 844 };
test.use({ viewport: PHONE });

function nonceOf(csp: string | undefined): string {
	const match = /script-src [^;]*'nonce-([^']+)'/.exec(csp ?? "");
	if (!match?.[1]) throw new Error(`no nonce in CSP: ${csp}`);
	return match[1];
}

test("renders content without javascript", async ({ browser }) => {
	const context = await browser.newContext({
		javaScriptEnabled: false,
		ignoreHTTPSErrors: true,
		viewport: PHONE,
	});
	const page = await context.newPage();
	await page.goto(ORIGIN);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		VILLAGE_HEADING,
	);
	await expect(page.getByText(OVERVIEW_TEXT)).toBeVisible();
	await context.close();
});

test("seeded news post is public", async ({ request }) => {
	const res = await request.get(`/api/public/news/${siteSeed().newsSlug}`);
	expect(res.status()).toBe(200);
	const lookup = (await res.json()) as PublicNewsLookup;
	expect(lookup).toMatchObject({
		result: "found",
		item: { title: SEED.news[0]?.title },
	});
});

test("makes no third-party requests", async ({ page }) => {
	const urls: string[] = [];
	page.on("request", (req) => urls.push(req.url()));
	await page.goto(ORIGIN, { waitUntil: "networkidle" });
	const foreign = urls.filter(
		(url) => !url.startsWith("data:") && new URL(url).origin !== ORIGIN,
	);
	expect(foreign).toEqual([]);
	expect(urls.length).toBeGreaterThan(1);
});

test("has no axe violations", async ({ page }) => {
	await page.goto(ORIGIN, { waitUntil: "networkidle" });
	const result = await analyzeAxe(page);
	expect(result.violations).toEqual([]);
});

test("sends csp with a fresh nonce per response", async ({ request }) => {
	const first = await request.get(ORIGIN);
	const second = await request.get(ORIGIN);
	const a = nonceOf(first.headers()["content-security-policy"]);
	const b = nonceOf(second.headers()["content-security-policy"]);
	expect(a).not.toBe(b);
	expect(await first.text()).toContain(`nonce="${a}"`);
	expect(await second.text()).toContain(`nonce="${b}"`);
});

// D-36: Caddy adds these to web pages, the API adds them to /api, and neither
// may double the other (Playwright joins repeated headers with a comma).
const SECURITY_HEADERS = {
	"strict-transport-security": "max-age=31536000",
	"x-content-type-options": "nosniff",
	"referrer-policy": "strict-origin-when-cross-origin",
};

for (const path of ["/", "/api/healthz"]) {
	test(`sends each security header once on ${path}`, async ({ request }) => {
		const res = await request.get(path);
		const headers = res.headers();
		for (const [name, value] of Object.entries(SECURITY_HEADERS)) {
			expect(headers[name], name).toBe(value);
		}
	});
}
