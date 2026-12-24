import { expect, test } from "@playwright/test";
import { SEED } from "./seed/site-seed";
import { siteSeed } from "./stack";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844.
test.use({ viewport: { width: 390, height: 844 } });

const { events, album } = SEED;

test("upcoming and past tabs", async ({ page }) => {
	await page.goto("/agenda");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Agenda kegiatan",
	);
	const tabs = page.getByRole("navigation", { name: "Saring waktu" });
	await expect(tabs.locator('[aria-current="true"]')).toHaveText("Akan datang");
	const list = page.locator("main .site-agenda > li");
	await expect(list.filter({ hasText: events.upcoming.title })).toHaveCount(1);
	await expect(list.filter({ hasText: events.past.title })).toHaveCount(0);
	// The card carries the date block, the time with its zone and the place.
	const card = list.filter({ hasText: events.upcoming.title });
	await expect(card.locator("time").first()).toBeVisible();
	await expect(card).toContainText(/\d{2}\.\d{2} WI[BT]A?/);
	await expect(card).toContainText(events.upcoming.location);
	await expect(card).toContainText(SEED.category);

	await tabs.getByRole("link", { name: "Telah lewat" }).click();
	await expect(page).toHaveURL(/\/agenda\?waktu=lalu$/);
	await expect(tabs.locator('[aria-current="true"]')).toHaveText("Telah lewat");
	await expect(list.filter({ hasText: events.past.title })).toHaveCount(1);
	await expect(list.filter({ hasText: events.upcoming.title })).toHaveCount(0);
});

test("cancelled event is listed with its label and note", async ({ page }) => {
	await page.goto("/agenda");
	const card = page
		.locator("main .site-agenda > li")
		.filter({ hasText: events.cancelled.title });
	await expect(card).toHaveCount(1);
	await expect(card.getByText("Dibatalkan")).toBeVisible();

	await page.goto(`/agenda/${siteSeed().cancelledEventSlug}`);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		events.cancelled.title,
	);
	const alert = page.locator("main .site-alert");
	await expect(alert).toContainText("Dibatalkan");
	await expect(alert).toContainText(events.cancelled.note);
});

test("event json-ld says cancelled", async ({ page }) => {
	const read = async (slug: string) => {
		await page.goto(`/agenda/${slug}`);
		return JSON.parse(
			(await page
				.locator('script[type="application/ld+json"]')
				.first()
				.textContent()) ?? "{}",
		);
	};
	const seed = siteSeed();
	const cancelled = await read(seed.cancelledEventSlug);
	expect(cancelled["@type"]).toBe("Event");
	expect(cancelled.eventStatus).toBe("https://schema.org/EventCancelled");
	expect(cancelled.name).toBe(events.cancelled.title);
	const upcoming = await read(seed.eventSlug);
	expect(upcoming.eventStatus).toBe("https://schema.org/EventScheduled");
	expect(upcoming.location.name).toBe(events.upcoming.location);
	await expect(
		page.getByRole("link", { name: "WhatsApp", exact: true }),
	).toBeVisible();
});

const PHOTOS = "main .site-photos a";

test("album photos open in the lightbox and arrows move", async ({ page }) => {
	await page.goto(`/galeri/${siteSeed().albumSlug}`, {
		waitUntil: "networkidle",
	});
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(album.title);
	await expect(page.locator(PHOTOS)).toHaveCount(album.photoCount);
	await page
		.getByRole("link", { name: `Perbesar foto: ${album.captions[0]}` })
		.click();
	const dialog = page.getByRole("dialog", { name: "Foto" });
	await expect(dialog).toBeVisible();
	await expect(dialog).toContainText("1 dari 3");
	await expect(dialog).toContainText(album.captions[0] ?? "");

	await page.keyboard.press("ArrowRight");
	await expect(dialog).toContainText("2 dari 3");
	await expect(dialog).toContainText(album.captions[1] ?? "");
	await dialog.getByRole("button", { name: "Foto berikutnya" }).click();
	await expect(dialog).toContainText("3 dari 3");
	await page.keyboard.press("ArrowLeft");
	await expect(dialog).toContainText("2 dari 3");
	await dialog.getByRole("button", { name: "Foto sebelumnya" }).click();
	await expect(dialog).toContainText("1 dari 3");
	await dialog.getByRole("button", { name: "Tutup" }).click();
	await expect(dialog).toBeHidden();
});

test("lightbox chunk loads only on click", async ({ page }) => {
	const scripts: string[] = [];
	page.on("request", (req) => {
		if (req.resourceType() === "script") scripts.push(req.url());
	});
	await page.goto(`/galeri/${siteSeed().albumSlug}`, {
		waitUntil: "networkidle",
	});
	const lightbox = () =>
		scripts.filter((url) => url.split("/").at(-1)?.includes("lightbox"));
	expect(scripts.length).toBeGreaterThan(0);
	expect(lightbox()).toEqual([]);
	await page.locator(PHOTOS).first().click();
	await expect(page.getByRole("dialog", { name: "Foto" })).toBeVisible();
	expect(lightbox()).toHaveLength(1);
});

test("the lightbox opens a new tab on modifier click", async ({
	page,
	context,
}) => {
	const path = `/galeri/${siteSeed().albumSlug}`;
	await page.goto(path, { waitUntil: "networkidle" });
	const opened = context.waitForEvent("page");
	await page
		.locator(PHOTOS)
		.first()
		.click({ modifiers: ["ControlOrMeta"] });
	await (await opened).close();
	expect(new URL(page.url()).pathname).toBe(path);
	await expect(page.getByRole("dialog", { name: "Foto" })).toHaveCount(0);
});

test("photo link works without javascript", async ({ browser }) => {
	const context = await browser.newContext({
		javaScriptEnabled: false,
		ignoreHTTPSErrors: true,
		viewport: { width: 390, height: 844 },
	});
	const page = await context.newPage();
	await page.goto(`/galeri/${siteSeed().albumSlug}`);
	const link = page.locator(PHOTOS).first();
	const href = await link.getAttribute("href");
	const largest = await link
		.locator("img")
		.getAttribute("srcset")
		.then(
			(srcset) =>
				(srcset ?? "")
					.split(",")
					.map((part) => part.trim().split(" "))
					.sort(
						(a, b) =>
							Number.parseInt(b[1] ?? "0", 10) -
							Number.parseInt(a[1] ?? "0", 10),
					)[0]?.[0],
		);
	expect(href).toBeTruthy();
	expect(href).toBe(largest);
	const image = await page.request.get(href ?? "");
	expect(image.status()).toBe(200);
	expect(image.headers()["content-type"]).toContain("image/");
	await context.close();
});

test("escape returns focus to the photo", async ({ page }) => {
	await page.goto(`/galeri/${siteSeed().albumSlug}`, {
		waitUntil: "networkidle",
	});
	const link = page.getByRole("link", {
		name: `Perbesar foto: ${album.captions[1]}`,
	});
	await link.click();
	const dialog = page.getByRole("dialog", { name: "Foto" });
	await expect(dialog).toContainText("2 dari 3");
	await page.keyboard.press("Escape");
	await expect(dialog).toBeHidden();
	await expect(link).toBeFocused();
});

test("escape in the lightbox leaves the panel behind it open", async ({
	page,
}) => {
	await page.goto(`/galeri/${siteSeed().albumSlug}`, {
		waitUntil: "networkidle",
	});
	const launcher = page.getByRole("button", {
		name: "Buka pengaturan aksesibilitas",
	});
	await launcher.click();
	await expect(
		page.getByRole("region", { name: "Aksesibilitas" }),
	).toBeVisible();
	// By keyboard: the open panel covers the photos on a phone.
	await page.locator(PHOTOS).first().press("Enter");
	const dialog = page.getByRole("dialog", { name: "Foto" });
	await expect(dialog).toBeVisible();

	await page.keyboard.press("Escape");
	await expect(dialog).toBeHidden();
	// Not the panel's visibility: a closing one stays visible as it slides out.
	await expect(launcher).toHaveAttribute("aria-expanded", "true");
});
