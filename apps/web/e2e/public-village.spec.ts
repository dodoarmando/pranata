import { expect, test } from "@playwright/test";
import type { PublicVillageMap } from "../src/api/public/model";
import { SEED } from "./seed/site-seed";
import { siteSeed } from "./stack";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844.
test.use({ viewport: { width: 390, height: 844 } });

const { government, indeksDesa, pages, map } = SEED;

test("profile shows vision, missions and the latest index", async ({
	page,
	request,
}) => {
	// Another spec rewrites the vision and clears the missions, so what the
	// page shows is compared with what the API holds now.
	const village = (await (await request.get("/api/public/village")).json()) as {
		vision?: string | null;
		missions: string[];
	};
	await page.goto("/profil");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Profil Desa",
	);
	// The overview's text may change too: only its presence is asserted.
	await expect(page.locator("main .site-prose").first()).not.toBeEmpty();

	const mission = page.locator("#visi-misi");
	if (village.vision || village.missions.length > 0) {
		await expect(
			mission.getByRole("heading", { name: "Visi & Misi" }),
		).toBeVisible();
		if (village.vision) await expect(mission).toContainText(village.vision);
		const items = mission.getByRole("listitem");
		await expect(items).toHaveCount(village.missions.length);
		for (const [index, text] of village.missions.entries())
			await expect(items.nth(index)).toHaveText(text);
	} else {
		await expect(mission).toHaveCount(0);
	}

	// The latest Edition is the 2024 Indeks Desa: its score, status and bars.
	const index = page.locator("#indeks-desa");
	await expect(index).toContainText("64,20");
	await expect(index).toContainText("Berkembang");
	await expect(index.locator(".site-bar-track")).toHaveCount(
		indeksDesa.indeksDesa.dimensions.length,
	);
	await expect(index).toContainText("Tata Kelola Pemerintahan");
	await expect(
		index.getByRole("link", { name: "Riwayat Indeks Desa" }),
	).toHaveAttribute("href", "/indeks-desa");

	const side = page.getByRole("navigation", { name: "Halaman profil" });
	await expect(side.getByRole("link", { name: "Profil Desa" })).toHaveAttribute(
		"aria-current",
		"page",
	);
	await expect(
		side.getByRole("link", { name: pages.history.title }),
	).toBeVisible();
});

test("a link to the anchor already open keeps the page", async ({ page }) => {
	// Following a link to the address already open (or the same link twice)
	// stays on the page: the server-rendered data must stay as it is instead
	// of being reloaded on the client.
	await page.goto("/profil#visi-misi");
	const link = page
		.getByRole("navigation", { name: "Halaman profil" })
		.getByRole("link", { name: "Visi & Misi" });
	await link.click();
	await link.click();
	await expect(page).toHaveURL(/\/profil#visi-misi$/);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Profil Desa",
	);
	await expect(page.getByText("tidak dapat dimuat")).toHaveCount(0);
});

test("government lists current officials, past heads and institutions", async ({
	page,
}) => {
	await page.goto("/pemerintahan");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Pemerintahan desa",
	);
	await expect(page.locator("main blockquote")).toBeVisible();

	const officials = page.locator("#perangkat");
	await expect(
		officials.getByRole("heading", { name: "Perangkat desa yang menjabat" }),
	).toBeVisible();
	await expect(officials).toContainText(government.head.name);
	await expect(officials).toContainText(government.secretary.name);
	await expect(officials).toContainText(government.secretary.position);
	// Only the active head is a current official.
	await expect(officials).not.toContainText(government.formerHead.name);

	const past = page.locator("#kepala-desa-terdahulu");
	await expect(
		past.getByRole("heading", { name: "Kepala desa dari masa ke masa" }),
	).toBeVisible();
	await expect(past).toContainText(government.formerHead.name);
	await expect(past).toContainText("1 Maret 2016–28 Februari 2022");
	await expect(past).not.toContainText(government.head.name);

	const bodies = page.locator("#lembaga");
	await expect(
		bodies.getByRole("heading", { name: "Lembaga desa" }),
	).toBeVisible();
	const bpd = bodies.getByRole("listitem").filter({
		hasText: government.institution.name,
	});
	await expect(bpd.first()).toContainText(government.institution.abbreviation);
	await expect(bpd.first()).toContainText(government.institution.description);
	for (const member of government.institution.members) {
		await expect(bpd.first()).toContainText(member.name);
		await expect(bpd.first()).toContainText(member.role);
	}
});

test("indeks desa labels both scales", async ({ page }) => {
	await page.goto("/indeks-desa");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Indeks Desa",
	);
	const editions = page.locator("main .site-edition");
	await expect(editions).toHaveCount(2);
	// Newest first.
	await expect(editions.first()).toContainText("2024");
	await expect(editions.first()).toContainText("Indeks Desa (0–100)");
	await expect(editions.first()).toContainText("Berkembang");
	await expect(editions.first()).toContainText("64,20");
	await expect(editions.last()).toContainText("2023");
	await expect(editions.last()).toContainText("IDM (0–1)");
	await expect(editions.last()).toContainText("Maju");
	await expect(editions.last()).toContainText("0,7312");
	// The scales differ: no change is shown across them.
	await expect(editions.first()).not.toContainText("dari edisi");
	await expect(editions.last().locator(".site-bar-track")).toHaveCount(
		indeksDesa.idm.dimensions.length,
	);
});

test("page sits under its menu", async ({ page }) => {
	const { pageSlugs } = siteSeed();
	await page.goto(`/halaman/${pageSlugs.history}`);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		pages.history.title,
	);
	const crumbs = page.getByRole("navigation", { name: "Breadcrumb" });
	await expect(crumbs.getByRole("listitem")).toHaveText([
		"Beranda",
		"Profil",
		pages.history.title,
	]);
	await expect(page.locator("main .site-prose")).toContainText(
		pages.history.paragraphs[0] ?? "",
	);
	const side = page.getByRole("navigation", { name: "Halaman profil" });
	await expect(
		side.getByRole("link", { name: pages.history.title }),
	).toHaveAttribute("aria-current", "page");
	await expect(side.getByRole("link", { name: "Profil Desa" })).toHaveAttribute(
		"href",
		"/profil",
	);
	await expect(
		side.getByRole("link", { name: pages.information.title }),
	).toHaveCount(0);
});

test("region map loads on tap and lists hamlets", async ({ page, request }) => {
	// The tiles are another host's: only the map's own request matters here.
	const tile = await request.get("/api/public/village/map");
	const tileHost = new URL(
		((await tile.json()) as PublicVillageMap).tile.url_template,
	).host;
	await page.route(
		(url) => url.host === tileHost,
		(route) => route.abort(),
	);
	await page.goto("/wilayah");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Wilayah & Peta",
	);
	const facts = page.locator("#fakta");
	await expect(facts).toContainText("Luas wilayah");
	await expect(facts).toContainText("Koordinat kantor desa");
	await expect(facts).toContainText(map.facts.borders.north);
	await expect(facts).toContainText(
		`${map.hamlets.length} / 1 / ${map.rw.rts.length}`,
	);
	await expect(
		page.getByRole("link", { name: /Petunjuk arah/ }),
	).toHaveAttribute("href", /./);

	const hamlets = page.locator("#dusun");
	for (const name of map.hamlets) await expect(hamlets).toContainText(name);

	await expect(page.locator(".leaflet-container")).toHaveCount(0);
	await page.getByRole("button", { name: "Tampilkan peta interaktif" }).click();
	await expect(page.locator(".leaflet-container")).toBeVisible();
});

// The map's component and Leaflet are separate chunks: either can fail, and
// the same page must be able to fetch it again.
for (const [name, chunk] of [
	["map", /\/village-map[^/]*\.js$/],
	["Leaflet", /\/leaflet[^/]*\.(js|css)$/],
] as const) {
	test(`map load failure offers a retry (${name} chunk)`, async ({ page }) => {
		let blocked = 0;
		await page.route(chunk, (route) => {
			blocked += 1;
			return route.abort();
		});
		await page.goto("/wilayah");
		const box = page.locator("#fakta .home-map");
		const status = box.getByRole("status");
		const retry = box.getByRole("button", { name: "Coba lagi" });
		await expect(status).toHaveText("");

		await box
			.getByRole("button", { name: "Tampilkan peta interaktif" })
			.click();
		await expect(status).toHaveText("Peta gagal dimuat.");
		await expect(status).toBeFocused();
		await page.keyboard.press("Tab");
		await expect(retry).toBeFocused();
		const first = blocked;
		expect(first).toBeGreaterThan(0);

		// Still blocked: the chunk is asked for again and the failure is told
		// again.
		await page.keyboard.press("Enter");
		await expect.poll(() => blocked).toBeGreaterThan(first);
		await expect(status).toBeFocused();

		// Held back, then let through: busy, and the focus stays on the button.
		let release = () => {};
		const held = new Promise<void>((resolve) => {
			release = resolve;
		});
		await page.unroute(chunk);
		await page.route(chunk, async (route) => {
			await held;
			await route.continue();
		});
		await retry.click();
		await expect(retry).toHaveAttribute("aria-busy", "true");
		// A busy region may keep what it says from a screen reader.
		await expect(
			page.locator('[aria-busy] [role="status"], [aria-busy][role="status"]'),
		).toHaveCount(0);
		// The message may hold the focus: it stays focusable through a retry.
		await expect(status).toHaveAttribute("tabindex", "-1");
		await expect(status).toHaveText("");
		await expect(retry).toBeFocused();
		release();
		await expect(box.locator(".leaflet-container")).toBeVisible();
		await expect(box.locator(".leaflet-container")).toBeFocused();
		await expect(page.locator("[aria-busy]")).toHaveCount(0);
	});
}

test("menu lists the seeded pages", async ({ page }) => {
	const { pageSlugs } = siteSeed();
	await page.goto("/");
	const menu = page.locator("header nav");
	const link = (title: string) =>
		menu.getByRole("link", { name: title, includeHidden: true });
	await expect(link(pages.history.title)).toHaveAttribute(
		"href",
		`/halaman/${pageSlugs.history}`,
	);
	await expect(link(pages.information.title)).toHaveAttribute(
		"href",
		`/halaman/${pageSlugs.information}`,
	);
	// Each page sits under its own group.
	const group = (label: string) =>
		menu.locator("details", {
			has: page.locator("summary", { hasText: label }),
		});
	await expect(
		group("Profil").getByRole("link", {
			name: pages.history.title,
			includeHidden: true,
		}),
	).toHaveCount(1);
	await expect(
		group("Informasi").getByRole("link", {
			name: pages.information.title,
			includeHidden: true,
		}),
	).toHaveCount(1);
});

test("officials share a row on a wide screen", async ({ page }) => {
	await page.setViewportSize({ width: 1280, height: 800 });
	await page.goto("/pemerintahan");
	const cards = page.locator("#perangkat li");
	const first = await cards.nth(0).boundingBox();
	const second = await cards.nth(1).boundingBox();
	expect(second?.y).toBe(first?.y);
	expect(second?.x).toBeGreaterThan(first?.x ?? 0);
});

test("official cards carry the acting mark", async ({ page }) => {
	await page.goto("/pemerintahan");
	const card = page
		.getByRole("listitem")
		.filter({ hasText: SEED.government.secretary.name });
	await expect(card).toHaveCount(1);
	await expect(card).toContainText("Plt.");
	await expect(
		page.getByRole("listitem").filter({ hasText: SEED.government.head.name }),
	).not.toContainText("Plt.");
});
