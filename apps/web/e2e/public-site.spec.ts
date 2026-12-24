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
				document.activeElement?.closest(
					"main, footer, .a11y-panel, .site-skip",
				) !== null,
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

	// The drawer opens with its groups unfolded, and a link to the same page
	// closes it with them still open: they are out of sight, so the next Escape
	// is the panel's.
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	await page.getByRole("button", { name: "Buka menu" }).click();
	// Not through `menu`: a closed drawer is out of the accessibility tree.
	const profil = page.locator("#menu details", { hasText: "Profil Desa" });
	await profil.getByRole("link", { name: "Visi & Misi" }).click();
	await expect(menu).toBeHidden();
	await expect(profil).toHaveJSProperty("open", true);

	await page.keyboard.press("Escape");
	await expect(panel).toBeHidden();
});

test("the phone menu shows the whole site at once", async ({ page }) => {
	await page.goto("/berita", { waitUntil: "networkidle" });
	await page.getByRole("button", { name: "Buka menu" }).click();
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	const groups = menu.locator("details");
	expect(await groups.count()).toBeGreaterThan(2);
	for (const group of await groups.all()) {
		await expect(group).toHaveJSProperty("open", true);
	}
	// By role only what can be seen counts: no link is one more tap away.
	const all = await menu.locator("a").count();
	expect(all).toBeGreaterThan(12);
	await expect(menu.getByRole("link")).toHaveCount(all);
	await expect(menu.locator('[aria-current="page"]')).toHaveText(/^Berita/);

	// As a bar the groups are dropdowns, and those start closed.
	await page.setViewportSize({ width: 1280, height: 800 });
	await expect(menu.locator("details[open]")).toHaveCount(0);
	await expect(menu).toBeVisible();
	expect(await page.evaluate(() => document.body.style.overflow)).toBe("");
});

test("the accessibility settings open from the open menu", async ({ page }) => {
	await page.goto("/", { waitUntil: "networkidle" });
	const menu = page.getByRole("navigation", { name: "Menu utama" });
	const panel = page.getByRole("region", { name: "Aksesibilitas" });
	const launcher = page.getByRole("button", {
		name: "Buka pengaturan aksesibilitas",
	});
	const openMenu = page.getByRole("button", { name: "Buka menu" });
	// The first time it opens, and the second time it is open already, under
	// the menu: either way it ends up in sight and in use.
	for (const _ of [1, 2]) {
		await openMenu.click();
		await expect(menu).toBeVisible();
		await launcher.click();
		await expect(menu).toBeHidden();
		await expect(panel).toBeVisible();
		await panel.getByRole("button", { name: "Teks besar" }).click();
		await expect(
			panel.getByRole("button", { name: "Teks besar" }),
		).toHaveAttribute("aria-pressed", "true");
	}
});

test("nothing floats over a control on a phone", async ({ page }) => {
	for (const path of ["/", "/kontak", "/dokumen"]) {
		await page.goto(path, { waitUntil: "networkidle" });
		const covered = await page.evaluate(async () => {
			const found = new Set<string>();
			const header = document.querySelector(".site-header");
			const controls = document.querySelectorAll<HTMLElement>(
				"main :is(a, button, input:not([type=hidden])), footer a",
			);
			const step = window.innerHeight / 2;
			for (let y = 0; y < document.documentElement.scrollHeight; y += step) {
				window.scrollTo(0, y);
				await new Promise((next) => requestAnimationFrame(next));
				const top = header?.getBoundingClientRect().bottom ?? 0;
				for (const control of controls) {
					const box = control.getClientRects()[0];
					// Only what is whole on the screen, below the header.
					if (
						!box?.width ||
						box.top < top ||
						box.bottom > window.innerHeight ||
						box.left < 0 ||
						box.right > window.innerWidth
					) {
						continue;
					}
					for (const x of [box.left + 4, box.right - 4]) {
						const hit = document.elementFromPoint(x, box.top + box.height / 2);
						if (hit && !control.contains(hit) && !hit.contains(control)) {
							found.add(control.outerHTML.slice(0, 120));
						}
					}
				}
			}
			return [...found];
		});
		expect(covered, path).toEqual([]);
	}
});

test("pages of one menu group lead to each other", async ({ page }) => {
	await page.goto("/berita", { waitUntil: "networkidle" });
	const tabs = page.getByRole("navigation", { name: "Halaman informasi" });
	await expect(tabs.locator('[aria-current="page"]')).toHaveText("Berita");
	await tabs.getByRole("link", { name: "Galeri" }).click();
	await expect(page).toHaveURL(/\/galeri$/);
	const current = tabs.locator('[aria-current="page"]');
	await expect(current).toHaveText("Galeri");
	// The row scrolls sideways on a phone and starts at the current page.
	await expect(current).toBeInViewport({ ratio: 1 });

	// A page on its own has no neighbours to show.
	await page.goto("/kontak");
	await expect(page.getByRole("navigation", { name: /^Halaman / })).toHaveCount(
		0,
	);
});

test("filters take one row on a phone", async ({ page }) => {
	await page.goto("/dokumen", { waitUntil: "networkidle" });
	const filters = page.getByRole("navigation", {
		name: "Saring jenis dokumen",
	});
	expect(await filters.getByRole("link").count()).toBeGreaterThan(5);
	expect((await filters.boundingBox())?.height).toBeLessThan(60);
	expect(await fitsViewport(page)).toBe(true);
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
	// The narrowest phone still sold, and a desktop where the menu is a bar.
	for (const width of [320, 1280]) {
		await page.setViewportSize({ width, height: 800 });
		expect(await fitsViewport(page), `${width}px`).toBe(true);
	}
	await page.setViewportSize(PHONE);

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
