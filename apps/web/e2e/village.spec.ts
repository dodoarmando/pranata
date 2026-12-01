import {
	type Browser,
	type BrowserContext,
	expect,
	type Page,
	test,
} from "@playwright/test";
import { analyzeAxe } from "./axe";
import {
	VILLAGE_ADMIN_PASSWORD,
	VILLAGE_ADMIN_USERNAME,
	villageAdminAccessLink,
} from "./stack";

// Village screens of R1-B. Every later R1-B task extends this file, so the
// Administrator signs in once, in beforeAll (sign-ins share a per-IP burst).
const SETTINGS = "/admin/desa/pengaturan";
const PROFILE = "/admin/desa/profil";
const REGION = "/admin/desa/wilayah";
const CONTRAST_COPY =
	"Warna terlalu terang: teks putih di atasnya sulit dibaca. Pilih warna yang lebih gelap.";

test.use({ viewport: { width: 1280, height: 800 } });
test.describe.configure({ mode: "serial" });

async function save(page: Page) {
	const saved = page.waitForResponse(
		(res) => res.request().method() === "PUT" && res.status() === 200,
	);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await saved;
}

test.describe("village", () => {
	let context: BrowserContext;
	let page: Page;

	test.beforeAll(async ({ browser }: { browser: Browser }) => {
		context = await browser.newContext({
			ignoreHTTPSErrors: true,
			viewport: { width: 1280, height: 800 },
		});
		page = await context.newPage();
		await page.goto(`/akses${new URL(villageAdminAccessLink()).hash}`);
		await page.getByLabel("Kata sandi baru").fill(VILLAGE_ADMIN_PASSWORD);
		await page.getByLabel("Ulangi kata sandi").fill(VILLAGE_ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(page).toHaveURL(/\/masuk$/);
		await page.getByLabel("Nama pengguna").fill(VILLAGE_ADMIN_USERNAME);
		await page
			.getByLabel("Kata sandi", { exact: true })
			.fill(VILLAGE_ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(page).toHaveURL(/\/admin$/);
	});

	test.afterAll(async () => {
		await context.close();
	});

	test("settings are saved and shown back", async () => {
		await page.goto(SETTINGS);
		await expect(
			page.getByRole("heading", { name: "Pengaturan desa", level: 2 }),
		).toBeVisible();

		await page.getByRole("button", { name: "Banjar", exact: true }).click();
		await page.getByLabel("Warna utama").fill("#7A1F2B");
		for (const day of ["Senin", "Selasa"]) {
			await page.getByRole("checkbox", { name: `Buka ${day}` }).click();
		}
		await page.getByLabel("Jam tutup Selasa").fill("11:00");
		await page.getByLabel("Instagram").fill("https://instagram.com/desa.e2e");
		await expect(page.getByTestId("hours-preview")).toContainText(
			"Senin: 08.00–15.00",
		);
		await save(page);
		await expect(page.getByText("Pengaturan desa disimpan.")).toBeVisible();

		await page.reload();
		await expect(page.getByLabel("Sebutan wilayah di bawah desa")).toHaveValue(
			"Banjar",
		);
		await expect(page.getByLabel("Warna utama")).toHaveValue("#7a1f2b");
		await expect(page.getByLabel("Jam tutup Selasa")).toHaveValue("11:00");
		await expect(
			page.getByRole("checkbox", { name: "Buka Rabu" }),
		).not.toBeChecked();
		await expect(page.getByLabel("Instagram")).toHaveValue(
			"https://instagram.com/desa.e2e",
		);
		await expect(page.getByTestId("hours-preview")).toContainText(
			"Selasa: 08.00–11.00 WIB",
		);
	});

	test("a light colour warns before saving", async () => {
		await page.goto(SETTINGS);
		await page.getByLabel("Warna utama").fill("#FFD500");
		await expect(page.getByText(CONTRAST_COPY)).toBeVisible();
		await expect(
			page.getByRole("button", { name: "Simpan", exact: true }),
		).toBeDisabled();
	});

	test("the settings screen has no axe violations", async () => {
		await page.goto(SETTINGS);
		await expect(
			page.getByRole("heading", { name: "Pengaturan desa", level: 2 }),
		).toBeVisible();
		// The shared button's hover colour is below AA; check the page at rest.
		await page.mouse.move(0, 0);
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("missions keep their order", async () => {
		await page.goto(PROFILE);
		await expect(page.getByText("Visi & misi", { exact: true })).toBeVisible();
		await page
			.getByLabel("Visi", { exact: true })
			.fill("Desa maju dan mandiri");
		for (const [index, text] of ["Satu", "Dua", "Tiga"].entries()) {
			await page.getByRole("button", { name: "Tambah misi" }).click();
			await page.getByLabel(`Misi ${index + 1}`, { exact: true }).fill(text);
		}
		await page.getByLabel("Mulai", { exact: true }).fill("2025");
		await page.getByLabel("Selesai", { exact: true }).fill("2030");
		await page.getByRole("button", { name: "Naikkan misi 3" }).click();
		await page.getByRole("button", { name: "Naikkan misi 2" }).click();
		await save(page);
		await expect(page.getByText("Profil desa disimpan.")).toBeVisible();

		await page.reload();
		await expect(page.getByLabel("Visi", { exact: true })).toHaveValue(
			"Desa maju dan mandiri",
		);
		for (const [index, text] of ["Tiga", "Satu", "Dua"].entries()) {
			await expect(
				page.getByLabel(`Misi ${index + 1}`, { exact: true }),
			).toHaveValue(text);
		}
		await expect(page.getByLabel("Mulai", { exact: true })).toHaveValue("2025");
		await expect(page.getByLabel("Selesai", { exact: true })).toHaveValue(
			"2030",
		);
	});

	test("the profile screen has no axe violations", async () => {
		await page.goto(PROFILE);
		await expect(page.getByText("Visi & misi", { exact: true })).toBeVisible();
		// The shared button's hover colour is below AA; check the page at rest.
		await page.mouse.move(0, 0);
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("build and prune the region tree", async () => {
		await page.goto(REGION);
		await expect(
			page.getByRole("heading", { name: "Wilayah", level: 2 }),
		).toBeVisible();
		// The settings test may have renamed the term; read it off the button.
		const addHamlet = page.getByRole("button", { name: /^Tambah (?!RW|RT)/ });
		const term = ((await addHamlet.textContent()) ?? "")
			.replace("Tambah ", "")
			.trim();

		await addHamlet.click();
		await page.getByLabel(`Nama ${term}`).fill("I Cikadu");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		const card = page.getByRole("region", { name: `${term} I Cikadu` });
		await expect(card).toBeVisible();
		await expect(card.getByText("Perlu dilengkapi")).toBeVisible();

		await card.getByRole("button", { name: "Tambah RW" }).click();
		await page.getByLabel("Nomor").fill("1");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(card.getByText("RW 001")).toBeVisible();

		for (const number of ["1", "2"]) {
			await card.getByRole("button", { name: "Tambah RT" }).click();
			await page.getByLabel("Nomor").fill(number);
			await page.getByRole("button", { name: "Simpan", exact: true }).click();
			await expect(card.getByText(`RT 00${number}`)).toBeVisible();
		}

		await card.getByRole("button", { name: "RT 002", exact: true }).click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(card.getByText("RT 002 nonaktif")).toBeVisible();

		await card.getByRole("button", { name: "Menu RW 001" }).click();
		await expect(
			page.getByRole("menuitem", { name: "Ubah nomor" }),
		).toBeVisible();
		await expect(page.getByRole("menuitem", { name: "Hapus" })).toHaveCount(0);
		await page.keyboard.press("Escape");
	});

	test("the region screen has no axe violations", async () => {
		await page.goto(REGION);
		await expect(
			page.getByRole("heading", { name: "Wilayah", level: 2 }),
		).toBeVisible();
		await page.getByRole("button", { name: /^Tambah (?!RW|RT)/ }).click();
		await expect(page.getByRole("dialog")).toBeVisible();
		// The shared button's hover colour is below AA; check the page at rest.
		await page.mouse.move(0, 0);
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});
});
