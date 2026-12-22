import { expect, type Page, test } from "@playwright/test";
import { analyzeAxe } from "./axe";
import { siteSeed } from "./stack";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844 unless it says otherwise.
const PHONE = { width: 390, height: 844 };
test.use({ viewport: PHONE });

// The seed sets the Village colour to #7a2e0e (e2e/seed/site-seed.ts).
const SEED_PRIMARY = "rgb(122, 46, 14)";

// The panel's lazy chunk, named in a11y-launcher.tsx.
const PANEL_CHUNK = /a11y-panel/;

async function fitsViewport(page: Page): Promise<boolean> {
	return page.evaluate(
		() =>
			document.documentElement.scrollWidth <=
			document.documentElement.clientWidth,
	);
}

test("primary colour comes from settings", async ({ page }) => {
	await page.goto("/");
	const primary = await page
		.locator("div.site")
		.evaluate((el) => getComputedStyle(el).getPropertyValue("--primary"));
	expect(primary.trim()).toBe(SEED_PRIMARY);
});

test("no layanan desa button and no population menu", async ({ page }) => {
	// D-04: the seed has no service_url, and the site never offers population data.
	await page.goto("/");
	await expect(page.getByRole("link", { name: /Layanan Desa/i })).toHaveCount(
		0,
	);
	await expect(page.getByText(/Data Penduduk/i)).toHaveCount(0);
});

test("mobile menu opens, closes on escape and returns focus to its button", async ({
	page,
}) => {
	await page.goto("/", { waitUntil: "networkidle" });
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	await expect(menu).toBeHidden();

	await page.getByRole("button", { name: "Buka menu" }).click();
	const close = page.getByRole("button", { name: "Tutup menu" });
	await expect(close).toHaveAttribute("aria-expanded", "true");
	await expect(close).toHaveAttribute("aria-controls", "menu");
	await expect(menu).toBeVisible();
	expect(await page.evaluate(() => document.body.style.overflow)).toBe(
		"hidden",
	);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// Focus starts in the drawer, and Tab never reaches the page it covers,
	// nor the skip link to it.
	await expect(menu.getByRole("link", { name: "Beranda" })).toBeFocused();
	expect(
		await page.locator(".site-skip").evaluate((el: HTMLElement) => el.inert),
	).toBe(true);
	for (let i = 0; i < 15; i++) {
		await page.keyboard.press("Tab");
		const covered = await page.evaluate(
			() =>
				document.activeElement?.closest("main, footer, .a11y, .site-skip") !==
				null,
		);
		expect(covered, `Tab ${i + 1} reached covered content`).toBe(false);
	}

	await page.keyboard.press("Escape");
	await expect(menu).toBeHidden();
	const open = page.getByRole("button", { name: "Buka menu" });
	await expect(open).toBeFocused();
	await expect(open).toHaveAttribute("aria-expanded", "false");
	expect(await page.evaluate(() => document.body.style.overflow)).toBe("");
});

test("escape closes the drawer, then the panel opened before it", async ({
	page,
}) => {
	await page.goto("/", { waitUntil: "networkidle" });
	const launcher = page.getByRole("button", {
		name: "Buka pengaturan aksesibilitas",
	});
	const panel = page.getByRole("region", { name: "Aksesibilitas" });
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	const openMenu = page.getByRole("button", { name: "Buka menu" });

	await launcher.click();
	await expect(panel).toBeVisible();
	await openMenu.click();
	await expect(menu).toBeVisible();

	await page.keyboard.press("Escape");
	await expect(menu).toBeHidden();
	await expect(openMenu).toBeFocused();
	// Not the panel's visibility: a closing one stays visible as it slides out.
	await expect(launcher).toHaveAttribute("aria-expanded", "true");

	await page.keyboard.press("Escape");
	await expect(panel).toBeHidden();
	await expect(launcher).toBeFocused();
});

test("nothing closed stays in the way of escape", async ({ page }) => {
	await page.goto("/profil#aksesibilitas", { waitUntil: "networkidle" });
	const panel = page.getByRole("region", { name: "Aksesibilitas" });
	await expect(panel).toBeVisible();

	// A link to the same page closes the drawer and leaves its group open (the
	// menu button would close the group too): the group is out of sight, so the
	// next Escape is the panel's.
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	await page.getByRole("button", { name: "Buka menu" }).click();
	// Not through `menu`: a closed drawer is out of the accessibility tree.
	const profil = page.locator("#menu details", { hasText: "Profil Desa" });
	await profil.locator("summary").click();
	await profil.getByRole("link", { name: "Visi & Misi" }).click();
	await expect(menu).toBeHidden();
	await expect(profil).toHaveJSProperty("open", true);

	await page.keyboard.press("Escape");
	await expect(panel).toBeHidden();
});

test("an open drawer follows the header when the screen turns", async ({
	page,
}) => {
	await page.goto("/", { waitUntil: "networkidle" });
	await page.getByRole("button", { name: "Buka menu" }).click();
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	await expect(menu).toBeVisible();

	const gap = async () => {
		const header = await page.locator(".site-header").boundingBox();
		const drawer = await menu.boundingBox();
		if (!header || !drawer) return Number.NaN;
		return Math.round(drawer.y - (header.y + header.height));
	};
	await expect.poll(gap).toBe(0);
	await page.setViewportSize({ width: PHONE.height, height: PHONE.width });
	await expect.poll(gap).toBe(0);
});

test.describe("desktop", () => {
	test.use({ viewport: { width: 1280, height: 800 } });

	test("escape closes the dropdown opened over the panel first", async ({
		page,
	}) => {
		await page.goto("/", { waitUntil: "networkidle" });
		const launcher = page.getByRole("button", {
			name: "Buka pengaturan aksesibilitas",
		});
		const panel = page.getByRole("region", { name: "Aksesibilitas" });
		await launcher.click();
		await expect(panel).toBeVisible();

		const menu = page.getByRole("navigation", { name: "Menu utama" });
		const informasi = menu.locator("details", { hasText: "Informasi" });
		await informasi.locator("summary").click();
		await expect(informasi).toHaveJSProperty("open", true);

		await page.keyboard.press("Escape");
		await expect(informasi).toHaveJSProperty("open", false);
		await expect(informasi.locator("summary")).toBeFocused();
		await expect(launcher).toHaveAttribute("aria-expanded", "true");

		await page.keyboard.press("Escape");
		await expect(panel).toBeHidden();
		await expect(launcher).toBeFocused();

		// A dropdown closed by an outside click leaves nothing behind.
		await launcher.click();
		await informasi.locator("summary").click();
		await expect(informasi).toHaveJSProperty("open", true);
		await page.getByRole("heading", { level: 1 }).click();
		await expect(informasi).toHaveJSProperty("open", false);
		await page.keyboard.press("Escape");
		await expect(panel).toBeHidden();
	});

	test("desktop dropdowns are keyboard operable", async ({ page }) => {
		await page.goto("/", { waitUntil: "networkidle" });
		const menu = page.getByRole("navigation", { name: "Menu utama" });
		const profil = menu.locator("summary", { hasText: "Profil" });
		await expect(page.getByRole("button", { name: "Buka menu" })).toBeHidden();

		for (let i = 0; i < 10; i++) {
			await page.keyboard.press("Tab");
			if (await profil.evaluate((el) => el === document.activeElement)) break;
		}
		await expect(profil).toBeFocused();

		const first = menu.getByRole("link", { name: /^Profil Desa/ });
		await expect(first).toBeHidden();
		await page.keyboard.press("Enter");
		await expect(first).toBeVisible();
		await page.keyboard.press("Tab");
		await expect(first).toBeFocused();

		await page.keyboard.press("Escape");
		await expect(first).toBeHidden();
		await expect(profil).toBeFocused();

		// One group open at a time, and an outside click closes it.
		await page.keyboard.press("Enter");
		await expect(first).toBeVisible();
		await menu.locator("summary", { hasText: "Informasi" }).click();
		await expect(first).toBeHidden();
		const berita = menu.getByRole("link", { name: /^Berita/ });
		await expect(berita).toBeVisible();
		await page.getByRole("heading", { level: 1 }).click();
		await expect(berita).toBeHidden();
	});

	// WCAG 2.4.11: an open dropdown covers the page under the header, so it
	// closes once keyboard focus moves past it.
	test("dropdown closes when focus leaves it", async ({ page }) => {
		await page.goto("/", { waitUntil: "networkidle" });
		const menu = page.getByRole("navigation", { name: "Menu utama" });
		const informasi = menu.locator("details", { hasText: "Informasi" });
		const summary = informasi.locator("summary");
		for (let i = 0; i < 15; i++) {
			await page.keyboard.press("Tab");
			if (await summary.evaluate((el) => el === document.activeElement)) break;
		}
		await expect(summary).toBeFocused();
		await page.keyboard.press("Enter");
		await expect(informasi).toHaveJSProperty("open", true);

		const links = informasi.locator(".site-submenu a");
		const count = await links.count();
		expect(count).toBeGreaterThan(0);
		for (let i = 0; i < count; i++) await page.keyboard.press("Tab");
		await expect(links.last()).toBeFocused();
		await page.keyboard.press("Tab");
		await expect(informasi).toHaveJSProperty("open", false);
		expect(
			await informasi.evaluate((el) => el.contains(document.activeElement)),
		).toBe(false);
	});
});

test("accessibility panel loads on demand and persists before first paint", async ({
	page,
}) => {
	const scripts: string[] = [];
	page.on("request", (req) => {
		if (req.resourceType() === "script") scripts.push(req.url());
	});
	await page.goto("/", { waitUntil: "networkidle" });
	expect(scripts.filter((url) => PANEL_CHUNK.test(url))).toEqual([]);

	const launcher = page.getByRole("button", {
		name: "Buka pengaturan aksesibilitas",
	});
	await launcher.click();
	const panel = page.getByRole("region", { name: "Aksesibilitas" });
	await expect(panel).toBeVisible();
	expect(scripts.some((url) => PANEL_CHUNK.test(url))).toBe(true);
	await expect(
		page.getByRole("button", { name: "Tutup pengaturan aksesibilitas" }),
	).toBeFocused();
	expect((await analyzeAxe(page)).violations).toEqual([]);

	await page.getByRole("button", { name: "Teks sangat besar" }).click();
	const contrast = page.getByRole("switch", { name: /Kontras tinggi/ });
	await contrast.click();
	await expect(contrast).toHaveAttribute("aria-checked", "true");

	await page.keyboard.press("Escape");
	await expect(panel).toBeHidden();
	await expect(launcher).toBeFocused();

	// No module script runs after this reload, so only the inline pre-paint
	// script can have applied the stored settings.
	const blocked: string[] = [];
	await page.route("**/*.js", (route) => {
		blocked.push(route.request().url());
		return route.abort();
	});
	await page.reload({ waitUntil: "load" });
	expect(blocked.length).toBeGreaterThan(0);
	const applied = await page.evaluate(() => ({
		size: document.documentElement.style.fontSize,
		contrast: document.documentElement.classList.contains("a11y-contrast"),
	}));
	expect(applied).toEqual({ size: "125%", contrast: true });
});

test("largest text keeps pages within the viewport", async ({ page }) => {
	await page.addInitScript(() => {
		localStorage.setItem(
			"a11y",
			JSON.stringify({ size: "125%", contrast: true }),
		);
	});
	await page.goto("/", { waitUntil: "networkidle" });
	expect(
		await page.evaluate(() => document.documentElement.style.fontSize),
	).toBe("125%");
	expect(await fitsViewport(page)).toBe(true);

	await page.getByRole("button", { name: "Buka menu" }).click();
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	await expect(menu).toBeVisible();
	expect(await fitsViewport(page)).toBe(true);
	await page.getByRole("button", { name: "Tutup menu" }).click();
	await expect(menu).toBeHidden();

	// A News Post: its title, the video and the share links stay inside.
	await page.goto(`/berita/${siteSeed().newsSlug}`, {
		waitUntil: "networkidle",
	});
	expect(await fitsViewport(page)).toBe(true);
});

test("unknown address is a 404 inside the layout", async ({ page }) => {
	const res = await page.goto("/tidak-ada", { waitUntil: "networkidle" });
	expect(res?.status()).toBe(404);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Halaman tidak ditemukan",
	);
	await expect(
		page.getByText("Alamat yang Anda buka tidak ada atau sudah dipindahkan."),
	).toBeVisible();
	await expect(page.locator('nav[aria-label="Menu utama"]')).toHaveCount(1);
	await expect(page.getByRole("search")).toBeVisible();
	await expect(page).toHaveTitle(/^Halaman tidak ditemukan · Desa /);
	await expect(page.locator('meta[name="robots"]')).toHaveAttribute(
		"content",
		"noindex",
	);
	expect((await analyzeAxe(page)).violations).toEqual([]);
});
