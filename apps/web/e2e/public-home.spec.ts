import {
	type APIRequestContext,
	expect,
	type Page,
	test,
} from "@playwright/test";
import type {
	PublicNewsLookup,
	PublicVillageMap,
} from "../src/api/public/model";
import { analyzeAxe } from "./axe";
import { SEED } from "./seed/site-seed";
import { ORIGIN, siteSeed } from "./stack";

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
		SEED.hero.heading,
	);
	await expect(page.getByText(SEED.news[0]?.title ?? "")).toBeVisible();
	await context.close();
});

// D-58: the sections in their fixed order; every one has seed content.
const SECTION_HEADINGS = [
	"Kantor desa",
	"Pengumuman",
	"Akses cepat",
	"Berita terbaru",
	"Agenda mendatang",
	"Galeri",
	"APBDes 2026",
	"Wilayah desa",
	"Sambutan Kepala Desa",
	"Dokumen terbaru",
	"Kontak penting",
	"Mitra desa",
];

test("sections appear in order", async ({ page }) => {
	await page.goto(ORIGIN);
	// The hero's h1 comes first, then each section's h2.
	await expect(page.locator("main :is(h1, section h2)")).toHaveText([
		SEED.hero.heading,
		...SECTION_HEADINGS,
	]);
	await expect(page.locator("main section h2")).toHaveText(SECTION_HEADINGS);
	// The tiles' heading is there for screen readers only.
	const tiles = page.getByRole("heading", { level: 2, name: "Akses cepat" });
	const box = await tiles.boundingBox();
	expect(box?.width ?? 0).toBeLessThanOrEqual(1);
	expect(box?.height ?? 0).toBeLessThanOrEqual(1);
});

test("the board says whether the office is open", async ({ page }) => {
	const office = homeSection(page, "Kantor desa");
	// Told by the visitor's clock: the HTML comes from the cache (D-12). A
	// Tuesday, 09.00 and then 20.00 in the Village (WIB).
	await page.clock.setFixedTime("2026-12-22T02:00:00Z");
	await page.goto(ORIGIN);
	await expect(office).toContainText(/Buka, sampai \d\d\.\d\d/);
	await page.clock.setFixedTime("2026-12-22T13:00:00Z");
	await page.reload();
	await expect(office).toContainText(/Tutup, buka besok \d\d\.\d\d/);
});

function homeSection(page: Page, heading: string) {
	return page.locator("main section", {
		has: page.getByRole("heading", { level: 2, name: heading }),
	});
}

test("cancelled event is labelled", async ({ page }) => {
	// D-26: a cancelled Event stays listed with its label.
	await page.goto(ORIGIN);
	const card = homeSection(page, "Agenda mendatang").locator("li", {
		hasText: SEED.events.cancelled.title,
	});
	await expect(card.getByText("Dibatalkan", { exact: true })).toBeVisible();
	const upcoming = homeSection(page, "Agenda mendatang").locator("li", {
		hasText: SEED.events.upcoming.title,
	});
	await expect(upcoming.getByText("Dibatalkan", { exact: true })).toHaveCount(
		0,
	);
});

const MAP_API = "/api/public/village/map";

async function publicMap(request: APIRequestContext) {
	const res = await request.get(MAP_API);
	expect(res.ok()).toBeTruthy();
	return (await res.json()) as PublicVillageMap;
}

test("map loads only on interaction", async ({ page, request }) => {
	// D-57, D-20, D-08: no Leaflet and no tile until the visitor asks.
	const map = await publicMap(request);
	const tileHost = new URL(map.tile.url_template).host;
	const urls: string[] = [];
	page.on("request", (req) => urls.push(req.url()));
	// The tiles themselves are not needed: only that the browser asks for them.
	await page.route(
		(url) => url.host === tileHost,
		(route) => route.abort(),
	);
	await page.goto(ORIGIN, { waitUntil: "networkidle" });
	expect(urls.filter((url) => /leaflet|village-map/i.test(url))).toEqual([]);
	expect(urls.filter((url) => url.includes(MAP_API))).toEqual([]);
	expect(urls.filter((url) => new URL(url).host === tileHost)).toEqual([]);

	await page.getByRole("button", { name: "Tampilkan peta interaktif" }).click();
	await expect
		.poll(() => urls.filter((url) => new URL(url).host === tileHost).length)
		.toBeGreaterThan(0);
	expect(urls.some((url) => /leaflet/i.test(url))).toBe(true);
	// The boundary comes with the map data, fetched only now.
	expect(urls.some((url) => url.includes(MAP_API))).toBe(true);
});

test("home html leaves the boundary out", async ({ request }) => {
	// The seed uploaded a boundary, but the cached home page never carries it.
	const map = await publicMap(request);
	expect(map.boundary).toMatchObject({ type: "Polygon" });
	const html = await (await request.get("/")).text();
	expect(html).not.toContain("Polygon");
	expect(html).not.toContain("101.600001");
});

test("map that cannot load says so", async ({ page }) => {
	// Scrolling starts this load, so the failure must not take the focus.
	await page.route(`**${MAP_API}`, (route) => route.abort());
	await page.goto(ORIGIN);
	const box = homeSection(page, "Wilayah desa").locator(".home-map");
	await box.scrollIntoViewIfNeeded();
	const status = box.getByRole("status");
	await expect(status).toHaveText("Peta gagal dimuat.");
	await expect(status).not.toBeFocused();
	await expect(box.getByRole("button", { name: "Coba lagi" })).toBeVisible();
	await expect(
		page.getByRole("heading", { level: 2, name: "Wilayah desa" }),
	).toBeVisible();
});

test("map markers take the village colour and name landmarks", async ({
	page,
	request,
}) => {
	const map = await publicMap(request);
	const tileHost = new URL(map.tile.url_template).host;
	await page.route(
		(url) => url.host === tileHost,
		(route) => route.abort(),
	);
	await page.goto(ORIGIN);
	await page.getByRole("button", { name: "Tampilkan peta interaktif" }).click();

	// The seed's colour, #7a2e0e, as the layout's --primary computes.
	const office = page.locator(".leaflet-marker-icon path").first();
	await expect(office).toHaveAttribute("fill", "rgb(122, 46, 14)");
	// So does the boundary.
	await expect(page.locator(".leaflet-overlay-pane path")).toHaveAttribute(
		"stroke",
		"rgb(122, 46, 14)",
	);

	const [school] = SEED.map.landmarks;
	await page.getByRole("button", { name: school?.name }).click();
	const popup = page.locator(".leaflet-popup-content");
	await expect(popup.locator("strong")).toHaveText(school?.name ?? "");
	await expect(popup).toContainText("Pendidikan");
});

test("directions link has the office coordinates", async ({ page }) => {
	await page.goto(ORIGIN);
	const link = homeSection(page, "Wilayah desa").getByRole("link", {
		name: "Petunjuk arah",
	});
	const { latitude, longitude } = SEED.map.office;
	await expect(link).toHaveAttribute(
		"href",
		`https://www.google.com/maps/dir/?api=1&destination=${latitude.toFixed(6)},${longitude.toFixed(6)}`,
	);
	await expect(link).toHaveAttribute("target", "_blank");
});

test("welcome keeps a single line break", async ({ page }) => {
	await page.goto(ORIGIN);
	const [firstLine = ""] = (SEED.welcome.paragraphs[1] ?? "").split("\n");
	const paragraph = homeSection(page, "Sambutan Kepala Desa")
		.locator("p")
		.filter({ hasText: firstLine });
	// innerText follows the rendering: the break shows only with pre-line.
	// biome-ignore lint/performance/useDomNodeTextContent: textContent would keep the newline whatever the CSS.
	expect(await paragraph.innerText()).toContain("\n");
});

test("welcome is signed by the seeded village head", async ({ page }) => {
	// D-24: the active Tenure of the village head signs the welcome.
	await page.goto(ORIGIN);
	const signature = homeSection(page, "Sambutan Kepala Desa").locator(
		"figcaption",
	);
	await expect(signature).toContainText(SEED.government.head.name);
	await expect(signature).toContainText("Kepala Desa");
});

test("the office is one tap away on the first screen", async ({ page }) => {
	await page.goto(ORIGIN);
	const office = page.getByRole("region", { name: "Kantor desa" });
	await expect(office).toContainText("Senin–Kamis");
	await expect(office.getByRole("link", { name: "WhatsApp" })).toHaveAttribute(
		"href",
		"https://wa.me/6281200000012",
	);
	await expect(
		office.getByRole("link", { name: SEED.settings.office.phone }),
	).toHaveAttribute("href", /^tel:\d+$/);
});

test("the map names its neighbours", async ({ page }) => {
	await page.goto(ORIGIN);
	const region = homeSection(page, "Wilayah desa");
	const box = await region.locator(".home-map").boundingBox();
	const { north, east, south, west } = SEED.map.facts.borders;
	const place = async (name: string) => {
		const at = await region.getByText(name, { exact: true }).boundingBox();
		if (!at || !box) throw new Error(`${name} is not on the page`);
		return at;
	};
	// Each on the side where it lies.
	expect((await place(north)).y).toBeLessThan(box?.y ?? 0);
	expect((await place(south)).y).toBeGreaterThan((box?.y ?? 0) + 100);
	expect((await place(west)).x).toBeLessThan(box?.x ?? 0);
	expect((await place(east)).x).toBeGreaterThan((box?.x ?? 0) + 100);
});

test("contacts call their numbers", async ({ page }) => {
	await page.goto(ORIGIN);
	const [ambulance] = SEED.contacts.items;
	const link = homeSection(page, "Kontak penting").getByRole("link", {
		name: `Telepon ${ambulance?.title}, ${ambulance?.phone}`,
	});
	await expect(link).toHaveAttribute("href", /^tel:/);
});

test("no population section", async ({ page }) => {
	// D-04: no population figures anywhere before the lock (D-89).
	await page.goto(ORIGIN);
	await expect(page.locator("main section h2")).toHaveCount(
		SECTION_HEADINGS.length,
	);
	await expect(page.getByText(/data penduduk/i)).toHaveCount(0);
	await expect(page.locator("#penduduk")).toHaveCount(0);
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

test("official cards carry the acting mark", async ({ page }) => {
	await page.goto("/");
	const card = page
		.getByRole("listitem")
		.filter({ hasText: SEED.government.secretary.name });
	await expect(card).toHaveCount(1);
	await expect(card).toContainText("Plt.");
	await expect(
		page.getByRole("listitem").filter({ hasText: SEED.government.head.name }),
	).not.toContainText("Plt.");
});
