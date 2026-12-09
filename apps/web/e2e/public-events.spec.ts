import { expect, test } from "@playwright/test";
import { SEED } from "./seed/site-seed";
import { siteSeed } from "./stack";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844.
test.use({ viewport: { width: 390, height: 844 } });

const { events } = SEED;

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
	await expect(page.getByRole("link", { name: "WhatsApp" })).toBeVisible();
});
