import { expect, test } from "@playwright/test";
import { SEED } from "./seed/site-seed";
import { siteSeed } from "./stack";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844.
test.use({ viewport: { width: 390, height: 844 } });

const PER_PAGE = 9;
const CARDS = "main .site-news-list > li";
const NEWS = SEED.news;

test("list pages by nine", async ({ page, request }) => {
	// Other specs publish posts too, so the total is read, not assumed.
	const { total } = (await (await request.get("/api/public/news")).json()) as {
		total: number;
	};
	expect(total).toBeGreaterThan(PER_PAGE);
	await page.goto("/berita");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Berita desa",
	);
	await expect(page.locator(CARDS)).toHaveCount(PER_PAGE);
	// The draft is nowhere in the list.
	await expect(page.getByText(SEED.draftNews.title)).toHaveCount(0);

	await page
		.getByRole("navigation", { name: "Halaman berita" })
		.getByRole("link", { name: "Halaman 2" })
		.click();
	await expect(page).toHaveURL(/\/berita\?halaman=2$/);
	await expect(page.locator(CARDS)).toHaveCount(
		Math.min(total - PER_PAGE, PER_PAGE),
	);
	await expect(
		page
			.getByRole("navigation", { name: "Halaman berita" })
			.locator('[aria-current="page"]'),
	).toHaveText("2");
});

test("category chip filters", async ({ page }) => {
	await page.goto("/berita");
	const chips = page.getByRole("navigation", { name: "Saring kategori" });
	await expect(chips.locator('[aria-current="true"]')).toHaveText("Semua");
	await chips.getByRole("link", { name: SEED.category }).click();
	await expect(page).toHaveURL(
		new RegExp(`/berita\\?kategori=${siteSeed().categoryId}$`),
	);
	await expect(chips.locator('[aria-current="true"]')).toHaveText(
		SEED.category,
	);
	// Only posts of that Category, and the seed's is among them.
	await expect(page.locator(CARDS)).toContainText(NEWS[2]?.title ?? "");
	await expect(
		page.locator(CARDS).filter({ hasText: NEWS[0]?.title }),
	).toHaveCount(0);
});

test("old news slug redirects with 301", async ({ request }) => {
	const seed = siteSeed();
	const res = await request.get(`/berita/${seed.movedNewsSlug}`, {
		maxRedirects: 0,
	});
	expect(res.status()).toBe(301);
	expect(res.headers().location).toMatch(
		new RegExp(`/berita/${seed.movedNewsTarget}$`),
	);
	const target = await request.get(`/berita/${seed.movedNewsTarget}`);
	expect(target.status()).toBe(200);
});

test("draft is not listed and is 404", async ({ page, request }) => {
	const title = SEED.draftNews.title;
	for (const path of ["/berita", "/berita?halaman=2"]) {
		await page.goto(path);
		await expect(page.getByText(title)).toHaveCount(0);
	}
	const res = await request.get(
		"/berita/rencana-kegiatan-yang-belum-diumumkan",
	);
	expect(res.status()).toBe(404);
	await page.goto("/berita/rencana-kegiatan-yang-belum-diumumkan");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Halaman tidak ditemukan",
	);
	await expect(page.locator('nav[aria-label="Menu utama"]')).toHaveCount(1);
});

test("an address with a NUL is 404", async ({ request }) => {
	for (const path of ["/berita", "/pengumuman", "/agenda", "/galeri"]) {
		const res = await request.get(`${path}/a%00`);
		expect(res.status(), path).toBe(404);
	}
});

test("news without cover renders no broken image", async ({ page }) => {
	const failed: string[] = [];
	page.on("requestfailed", (req) => failed.push(req.url()));
	await page.goto(`/berita/${siteSeed().newsNoCoverSlug}`, {
		waitUntil: "networkidle",
	});
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		NEWS[1]?.title ?? "",
	);
	await expect(page.locator("article figure")).toHaveCount(0);
	await expect(page.locator("article img")).toHaveCount(0);
	expect(failed).toEqual([]);
});

test("title with ampersand is escaped", async ({ page, request }) => {
	const title = NEWS[0]?.title ?? "";
	expect(title).toContain("&");
	const html = await (
		await request.get(`/berita/${siteSeed().newsSlug}`)
	).text();
	expect(html).toContain("prioritas &amp; anggaran");
	expect(html).not.toContain("prioritas & anggaran</h1>");
	await page.goto(`/berita/${siteSeed().newsSlug}`);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
	expect(await page.title()).toContain(title);
	await expect(
		page.getByRole("link", { name: "WhatsApp", exact: true }),
	).toHaveAttribute(
		"href",
		new RegExp(encodeURIComponent(title).replace(/%20/g, "(%20|\\+)")),
	);
});

test("youtube loads only after a click", async ({ page }) => {
	const requests: string[] = [];
	page.on("request", (req) => requests.push(req.url()));
	await page.route("**/www.youtube-nocookie.com/**", (route) =>
		route.fulfill({ contentType: "text/html", body: "<html></html>" }),
	);
	await page.goto(`/berita/${siteSeed().newsSlug}`, {
		waitUntil: "networkidle",
	});
	const facade = page.locator("article a.yt-facade");
	await expect(facade).toHaveCount(1);
	expect(requests.filter((url) => url.includes("youtube-nocookie"))).toEqual(
		[],
	);

	await facade.click();
	const frame = page.locator("article iframe.yt-frame");
	await expect(frame).toHaveAttribute(
		"src",
		new RegExp(
			`^https://www\\.youtube-nocookie\\.com/embed/${SEED.youtubeVideoId}`,
		),
	);
	await expect(frame).toBeFocused();
	expect(requests.some((url) => url.includes("youtube-nocookie"))).toBe(true);
});

test("article has open graph and json-ld", async ({ page }) => {
	const seed = siteSeed();
	await page.goto(`/berita/${seed.newsSlug}`);
	const meta = (property: string) =>
		page.locator(`meta[property="${property}"]`).getAttribute("content");
	expect(await meta("og:type")).toBe("article");
	expect(await meta("og:title")).toContain(NEWS[0]?.title ?? "");
	expect(await meta("og:image")).toMatch(/^https?:\/\/.+\/media\//);
	await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
		"href",
		new RegExp(`/berita/${seed.newsSlug}$`),
	);
	const ld = JSON.parse(
		(await page
			.locator('script[type="application/ld+json"]')
			.first()
			.textContent()) ?? "{}",
	);
	expect(ld["@type"]).toBe("NewsArticle");
	expect(ld.headline).toBe(NEWS[0]?.title);
	expect(ld.datePublished).toMatch(/^\d{4}-\d{2}-\d{2}T.*Z$/);
	expect(ld.image[0]).toMatch(/^https?:\/\/.+\/media\//);
	expect(ld.publisher.name).toMatch(/^Desa /);
});

test("ended announcement is not listed", async ({ page, request }) => {
	const seed = siteSeed();
	await page.goto("/pengumuman");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Pengumuman",
	);
	await expect(
		page.getByRole("link", { name: SEED.announcements.current.title }),
	).toBeVisible();
	await expect(
		page.getByText("Berlaku", { exact: false }).first(),
	).toBeVisible();
	await expect(page.getByText(SEED.announcements.ended.title)).toHaveCount(0);
	// Neither the current address of the ended one nor its old address
	// leads anywhere: no redirect to a 404.
	for (const slug of [
		seed.endedAnnouncementOldSlug,
		SEED.announcements.ended.newSlug,
	]) {
		const res = await request.get(`/pengumuman/${slug}`, { maxRedirects: 0 });
		expect(res.status()).toBe(404);
	}
});

test("page past the end shows the empty message", async ({ page }) => {
	const res = await page.goto("/berita?halaman=99");
	expect(res?.status()).toBe(200);
	await expect(
		page.getByText("Tidak ada berita di halaman ini."),
	).toBeVisible();
	await page.getByRole("link", { name: "Ke halaman pertama" }).click();
	await expect(page).toHaveURL(/\/berita$/);
	await expect(page.locator(CARDS)).toHaveCount(PER_PAGE);
});

// A parameter the HTML cache key drops must not reach the render either:
// the words of a search (only /cari reads them) and a tracking tag (a link
// shared through WhatsApp). Otherwise the cached page would carry a match id
// no other visitor's client computes, and hydration would load it again.
for (const name of ["q", "fbclid"]) {
	test(`a ${name} parameter does not poison the cached list`, async ({
		browser,
		request,
	}) => {
		// A page number no other spec opens, so the first request renders the
		// page (MISS) and the second is served from what it cached.
		const halaman = String(5000 + Math.floor(Math.random() * 4000));
		const word = "kataracun";
		const first = await request.get(
			`/berita?halaman=${halaman}&${name}=${word}`,
		);
		expect(first.status()).toBe(200);
		expect(first.headers()["x-cache"]).toBe("MISS");

		const context = await browser.newContext({
			viewport: { width: 390, height: 844 },
		});
		const page = await context.newPage();
		// Document requests, not frame navigations: hydration replaces the
		// history entry, which counts as a (same-document) navigation.
		let loads = 0;
		page.on("request", (req) => {
			if (req.resourceType() === "document") loads += 1;
		});
		const res = await page.goto(`/berita?halaman=${halaman}`);
		expect(res?.status()).toBe(200);
		expect(res?.headers()["x-cache"]).toBe("HIT");
		// Hydration runs after load; a mismatch would load the page again (and
		// again), so the wait for another document request must run out. The
		// count also covers a request made before this wait began.
		await expect(
			page.waitForEvent("request", {
				predicate: (req) => req.resourceType() === "document",
				timeout: 3000,
			}),
		).rejects.toThrow(/Timeout 3000ms/);
		expect(loads).toBe(1);
		await expect(
			page.getByText("Tidak ada berita di halaman ini."),
		).toBeVisible();
		await expect(page.locator(`a[href*="${word}"]`)).toHaveCount(0);
		expect(await page.content()).not.toContain(word);
		await context.close();
	});
}
