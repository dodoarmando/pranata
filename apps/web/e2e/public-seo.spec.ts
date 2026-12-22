import { expect, test } from "@playwright/test";
import { publicRoutes } from "./public-routes";
import { SEED } from "./seed/site-seed";
import { siteSeed } from "./stack";

test.use({ viewport: { width: 390, height: 844 } });

const FIXED = [
	"/",
	"/profil",
	"/wilayah",
	"/pemerintahan",
	"/apbdes",
	"/indeks-desa",
	"/berita",
	"/pengumuman",
	"/agenda",
	"/galeri",
	"/dokumen",
	"/kontak",
];

test("sitemap lists fixed routes and seeded items", async ({
	page,
	request,
	baseURL,
}) => {
	const seed = siteSeed();
	const response = await request.get("/sitemap.xml");
	expect(response.status()).toBe(200);
	expect(response.headers()["content-type"]).toBe(
		"application/xml; charset=utf-8",
	);
	expect(response.headers()["cache-control"]).toBe("public, max-age=300");
	const body = await response.text();
	// Parsed by the browser's own XML parser.
	await page.goto("/robots.txt");
	const locs = await page.evaluate((xml) => {
		const doc = new DOMParser().parseFromString(xml, "application/xml");
		if (doc.querySelector("parsererror")) throw new Error("not XML");
		return [...doc.querySelectorAll("url > loc")].map((n) => n.textContent);
	}, body);
	const origin = (baseURL ?? "").replace(/\/+$/, "");
	for (const path of FIXED) expect(locs).toContain(`${origin}${path}`);
	for (const path of [
		`/berita/${seed.newsSlug}`,
		`/pengumuman/${seed.announcementSlug}`,
		`/agenda/${seed.eventSlug}`,
		`/galeri/${seed.albumSlug}`,
		`/halaman/${seed.pageSlugs.history}`,
	]) {
		expect(locs).toContain(`${origin}${path}`);
	}
	expect(locs.every((loc) => loc?.startsWith(`${origin}/`))).toBe(true);
	expect(body).not.toContain(SEED.draftNews.title);
	expect(body).toContain("<lastmod>");
});

test("rss lists nine news posts with absolute links", async ({
	page,
	request,
	baseURL,
}) => {
	const response = await request.get("/rss.xml");
	expect(response.status()).toBe(200);
	expect(response.headers()["content-type"]).toBe(
		"application/rss+xml; charset=utf-8",
	);
	const body = await response.text();
	const origin = (baseURL ?? "").replace(/\/+$/, "");
	// Parsed by the browser's own XML parser, which also checks the namespace.
	await page.goto("/robots.txt");
	const self = await page.evaluate((xml) => {
		const doc = new DOMParser().parseFromString(xml, "application/xml");
		if (doc.querySelector("parsererror")) throw new Error("not XML");
		return doc
			.getElementsByTagNameNS("http://www.w3.org/2005/Atom", "link")[0]
			?.getAttribute("href");
	}, body);
	expect(self).toBe(`${origin}/rss.xml`);
	expect(body).toContain('<rss version="2.0" ');
	expect(body).toContain("<language>id</language>");
	expect(body).toMatch(/<title>Berita Desa [^<]+<\/title>/);
	const links = [...body.matchAll(/<item>.*?<link>([^<]+)<\/link>/g)].map(
		(m) => m[1],
	);
	expect(links).toHaveLength(9);
	for (const link of links)
		expect(link).toMatch(new RegExp(`^${origin}/berita/`));
	expect(body.match(/<guid>/g)).toHaveLength(9);
	expect(
		body.match(/<pubDate>[A-Z][a-z]{2}, \d{2} [A-Z][a-z]{2} \d{4} /g),
	).toHaveLength(9);
	expect(body).not.toContain(SEED.draftNews.title);
});

test("robots points at the sitemap", async ({ request, baseURL }) => {
	const response = await request.get("/robots.txt");
	expect(response.status()).toBe(200);
	const body = await response.text();
	const origin = (baseURL ?? "").replace(/\/+$/, "");
	expect(body.split("\n")).toEqual([
		"User-agent: *",
		"Disallow: /admin",
		"Disallow: /masuk",
		"Disallow: /akses",
		`Sitemap: ${origin}/sitemap.xml`,
		"",
	]);
});

test("every public page has a canonical and og tags", async ({
	page,
	baseURL,
}) => {
	const origin = (baseURL ?? "").replace(/\/+$/, "");
	for (const route of publicRoutes()) {
		await page.goto(route.path);
		const canonical = page.locator('link[rel="canonical"]');
		await expect(canonical, route.path).toHaveCount(1);
		const href = (await canonical.getAttribute("href")) ?? "";
		expect(href.startsWith(`${origin}/`), route.path).toBe(true);
		expect(href, route.path).not.toContain("fbclid");
		for (const property of ["og:title", "og:url", "og:type", "og:site_name"]) {
			await expect(
				page.locator(`meta[property="${property}"]`),
				`${route.path} ${property}`,
			).toHaveCount(1);
		}
		await expect(
			page.locator('link[rel="alternate"][type="application/rss+xml"]'),
			route.path,
		).toHaveAttribute("href", "/rss.xml");
		const robots = page.locator('meta[name="robots"]');
		if (route.path.startsWith("/cari")) {
			await expect(robots).toHaveAttribute("content", "noindex");
		} else {
			await expect(robots, route.path).toHaveCount(0);
		}
	}
});

test("news post has a twitter card with its cover", async ({ page }) => {
	await page.goto(`/berita/${siteSeed().newsSlug}`);
	await expect(page.locator('meta[name="twitter:card"]')).toHaveAttribute(
		"content",
		"summary_large_image",
	);
	await expect(page.locator('meta[property="og:image"]')).toHaveAttribute(
		"content",
		/^https?:\/\/.+\/media\//,
	);
});
