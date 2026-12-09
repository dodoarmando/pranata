import { resolve } from "node:path";
import {
	type Browser,
	type BrowserContext,
	type Dialog,
	expect,
	type Locator,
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
const GOVERNMENT = "/admin/desa/perangkat";
const INSTITUTIONS = "/admin/desa/lembaga";
const INDEKS_DESA = "/admin/desa/indeks-desa";
const MAP = "/admin/desa/peta";
const POLYGON = resolve(
	import.meta.dirname,
	"fixtures/boundary-polygon.geojson",
);
const UTM = resolve(import.meta.dirname, "fixtures/boundary-utm.geojson");
const PHOTO = resolve(import.meta.dirname, "fixtures/gps-photo.jpg");
const USERS = "/admin/sistem/pengguna";
const STILL_HELD = "Jabatan ini masih dipegang. Akhiri dulu masa jabatannya.";
const OVERLAPS =
	"Masa jabatan ini bertumpuk dengan masa jabatan lain pada jabatan yang sama.";
// A 1x1 transparent PNG: stands in for every map tile, so no test reaches the internet.
const TILE = Buffer.from(
	"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
	"base64",
);
const TILE_HOSTS =
	/^https:\/\/(tile\.openstreetmap\.org|server\.arcgisonline\.com)\//;
const CONTRAST_COPY =
	"Warna terlalu terang: teks putih di atasnya sulit dibaca. Pilih warna yang lebih gelap.";

test.use({ viewport: { width: 1280, height: 800 } });
// A retry of a serial block starts in the middle of its state, so it would fail
// for the wrong reason or pass by accident: it must fail once, loudly.
test.describe.configure({ mode: "serial", retries: 0 });

async function save(page: Page) {
	const saved = page.waitForResponse(
		(res) => res.request().method() === "PUT" && res.status() === 200,
	);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await saved;
}

async function choose(scope: Locator, label: string, option: string | RegExp) {
	await scope.getByLabel(label, { exact: true }).click();
	await scope.page().getByRole("option", { name: option }).click();
}

// Opens "Catat masa jabatan", picks a Position and either a listed Official or
// a new one, then saves. The dialog is left open when the API refuses.
async function recordTenure(
	page: Page,
	position: string | RegExp,
	official: { newName: string } | { existing: string },
	dates?: { start: string; end?: string },
) {
	await page.getByRole("button", { name: "Catat masa jabatan" }).click();
	const dialog = page.getByRole("dialog", { name: "Catat masa jabatan" });
	await choose(dialog, "Jabatan", position);
	if ("newName" in official) {
		await choose(dialog, "Perangkat desa", "Tambah perangkat desa baru…");
		const nested = page.getByRole("dialog", { name: "Tambah perangkat desa" });
		await nested.getByLabel("Nama lengkap").fill(official.newName);
		await nested.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(nested).toBeHidden();
		await expect(dialog.getByLabel("Perangkat desa")).toContainText(
			official.newName,
		);
	} else {
		await choose(dialog, "Perangkat desa", official.existing);
	}
	if (dates) {
		await dialog.getByLabel("Mulai", { exact: true }).fill(dates.start);
		if (dates.end) await dialog.getByLabel(/^Selesai/).fill(dates.end);
	}
	await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
	return dialog;
}

test.describe("village", () => {
	let context: BrowserContext;
	let page: Page;

	test.beforeAll(async ({ browser }: { browser: Browser }) => {
		context = await browser.newContext({
			ignoreHTTPSErrors: true,
			viewport: { width: 1280, height: 800 },
		});
		await context.route(TILE_HOSTS, (route) =>
			route.fulfill({ contentType: "image/png", body: TILE }),
		);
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
		// The site seed opens Monday to Friday: closing Wednesday and opening
		// Saturday are the changes. An unticked day opens with the default hours.
		await page.getByRole("checkbox", { name: "Buka Rabu" }).click();
		await page.getByRole("checkbox", { name: "Buka Sabtu" }).click();
		await expect(page.getByLabel("Jam buka Sabtu")).toHaveValue("08:00");
		await expect(page.getByLabel("Jam tutup Sabtu")).toHaveValue("15:00");
		await page.getByLabel("Jam tutup Selasa").fill("11:00");
		await page.getByLabel("Instagram").fill("https://instagram.com/desa.e2e");
		await expect(page.getByTestId("hours-preview")).toContainText(
			"Senin: 08.00–15.00",
		);
		await expect(page.getByTestId("hours-preview")).toContainText(
			"Sabtu: 08.00–15.00",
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
		await expect(
			page.getByRole("checkbox", { name: "Buka Sabtu" }),
		).toBeChecked();
		await expect(page.getByLabel("Jam tutup Sabtu")).toHaveValue("15:00");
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

		await card
			.getByRole("button", { name: "RT 002 di RW 001", exact: true })
			.click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(card.getByText("RT 002 nonaktif")).toBeVisible();
		// The RT menu may still be closing; opening the RW menu now would leave
		// two "Ubah nomor" items on the page.
		await expect(page.getByRole("menu")).toHaveCount(0);

		await card.getByRole("button", { name: "Menu RW 001" }).click();
		await expect(
			page.getByRole("menuitem", { name: "Ubah nomor" }),
		).toBeVisible();
		await expect(page.getByRole("menuitem", { name: "Hapus" })).toHaveCount(0);
		await page.keyboard.press("Escape");
	});

	test("rt badges name their rw", async () => {
		await page.goto(REGION);
		const card = page.getByRole("region").filter({ hasText: "RW 001" }).first();
		await expect(
			card.getByRole("button", { name: "RT 001 di RW 001", exact: true }),
		).toBeVisible();
		await expect(
			card.getByRole("button", { name: "RT 002 nonaktif di RW 001" }),
		).toBeVisible();
		await expect(
			card.getByRole("button", { name: "RT 001", exact: true }),
		).toHaveCount(0);
	});

	test("delete asks for confirmation", async () => {
		await page.goto(REGION);
		const card = page.getByRole("region").filter({ hasText: "RW 001" }).first();
		await card.getByRole("button", { name: "Tambah RT" }).click();
		await page.getByLabel("Nomor").fill("3");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		const badge = card.getByRole("button", { name: "RT 003 di RW 001" });
		await expect(badge).toBeVisible();

		await badge.click();
		await page.getByRole("menuitem", { name: "Hapus" }).click();
		const dialog = page.getByRole("dialog", { name: "Hapus RT 003?" });
		await expect(dialog).toBeVisible();
		await dialog.getByRole("button", { name: "Batal" }).click();
		await expect(dialog).toBeHidden();
		await expect(badge).toBeVisible();

		await badge.click();
		await page.getByRole("menuitem", { name: "Hapus" }).click();
		await dialog.getByRole("button", { name: "Hapus", exact: true }).click();
		await expect(page.getByText("RT 003 dihapus.")).toBeVisible();
		await expect(badge).toHaveCount(0);
	});

	test("the region screen has no axe violations", async () => {
		await page.goto(REGION);
		await expect(
			page.getByRole("heading", { name: "Wilayah", level: 2 }),
		).toBeVisible();
		await page.getByRole("button", { name: /^Tambah (?!RW|RT)/ }).click();
		await expect(page.getByRole("dialog")).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});
	test("record and end a tenure", async () => {
		await page.goto(GOVERNMENT);
		await expect(
			page.getByRole("heading", { name: "Perangkat desa", level: 2 }),
		).toBeVisible();

		// The site seed already holds the village head and the secretary, so the
		// test adds a Position of its own and counts the tabs relative to it.
		await page.getByRole("button", { name: "Tambah jabatan" }).click();
		const added = page.getByRole("dialog", { name: "Tambah jabatan" });
		await added.getByLabel("Nama jabatan").fill("Kaur Umum");
		await added.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(added).toBeHidden();
		const countOf = async (tab: RegExp) =>
			Number(
				/\((\d+)\)/.exec(
					(await page.getByRole("tab", { name: tab }).textContent()) ?? "",
				)?.[1],
			);
		const serving = await countOf(/^Menjabat/);
		const history = await countOf(/^Riwayat/);

		const recorded = await recordTenure(page, "Kaur Umum", {
			newName: "Budi Santoso",
		});
		await expect(recorded).toBeHidden();
		await expect(
			page.getByRole("tab", { name: `Menjabat (${serving + 1})` }),
		).toBeVisible();
		const row = page.getByRole("row", { name: /Budi Santoso/ });
		await expect(row).toContainText("Kaur Umum");
		await expect(row).toContainText("Tanpa NIPD");
		await expect(row).toContainText("Definitif");

		// The Position is held, so a second Official cannot take it.
		await page.getByRole("button", { name: "Catat masa jabatan" }).click();
		const second = page.getByRole("dialog", { name: "Catat masa jabatan" });
		await choose(second, "Jabatan", /^Kaur Umum · dipegang Budi Santoso/);
		await choose(second, "Perangkat desa", "Tambah perangkat desa baru…");
		const nested = page.getByRole("dialog", { name: "Tambah perangkat desa" });
		await nested.getByLabel("Nama lengkap").fill("Siti Aminah");
		await nested.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(nested).toBeHidden();
		await second.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(second.getByRole("alert")).toHaveText(
			"Jabatan ini masih dipegang. Akhiri dulu masa jabatannya.",
		);
		await second.getByRole("button", { name: "Batal" }).click();
		await expect(second).toBeHidden();

		await page
			.getByRole("button", { name: "Menu Budi Santoso, Kaur Umum" })
			.click();
		await page.getByRole("menuitem", { name: "Akhiri masa jabatan" }).click();
		const end = page.getByRole("dialog", { name: "Akhiri masa jabatan" });
		await end.getByRole("button", { name: "Akhiri", exact: true }).click();
		await expect(end).toBeHidden();

		await expect(
			page.getByRole("tab", { name: `Riwayat (${history + 1})` }),
		).toBeVisible();
		await page.getByRole("tab", { name: /^Riwayat/ }).click();
		await expect(page.getByRole("row", { name: /Budi Santoso/ })).toBeVisible();
		await page.getByRole("tab", { name: /^Menjabat/ }).click();
		await expect(page.getByText("Budi Santoso")).toHaveCount(0);
	});

	test("an ended tenure can be reopened", async () => {
		await page.goto(GOVERNMENT);
		await page.getByRole("button", { name: "Tambah jabatan" }).click();
		const added = page.getByRole("dialog", { name: "Tambah jabatan" });
		await added.getByLabel("Nama jabatan").fill("Bendahara");
		await added.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(added).toBeHidden();

		// Past dates keep the scenario independent of today.
		const recorded = await recordTenure(
			page,
			"Bendahara",
			{ newName: "Rina Pertiwi" },
			{ start: "2020-01-01", end: "2021-12-31" },
		);
		await expect(recorded).toBeHidden();

		const reopen = async () => {
			await page.getByRole("tab", { name: /^Riwayat/ }).click();
			await page
				.getByRole("button", { name: "Menu Rina Pertiwi, Bendahara" })
				.click();
			await page.getByRole("menuitem", { name: "Ubah", exact: true }).click();
			const dialog = page.getByRole("dialog", { name: "Ubah masa jabatan" });
			await dialog
				.getByRole("button", { name: "Kosongkan tanggal selesai" })
				.click();
			await expect(dialog.getByLabel(/^Selesai/)).toHaveValue("");
			await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
			return dialog;
		};
		const endAgain = async (name: string, on: string) => {
			await page.getByRole("tab", { name: /^Menjabat/ }).click();
			await page
				.getByRole("button", { name: `Menu ${name}, Bendahara` })
				.click();
			await page.getByRole("menuitem", { name: "Akhiri masa jabatan" }).click();
			const end = page.getByRole("dialog", { name: "Akhiri masa jabatan" });
			await end.getByLabel("Tanggal berakhir").fill(on);
			await end.getByRole("button", { name: "Akhiri", exact: true }).click();
			await expect(end).toBeHidden();
		};

		// Nothing else holds Bendahara, so the Tenure runs again.
		await expect(await reopen()).toBeHidden();
		await page.getByRole("tab", { name: /^Menjabat/ }).click();
		await expect(page.getByRole("row", { name: /Rina Pertiwi/ })).toBeVisible();
		await endAgain("Rina Pertiwi", "2021-12-31");

		// Someone else now holds Bendahara.
		const next = await recordTenure(
			page,
			"Bendahara",
			{ newName: "Dedi Kurniawan" },
			{ start: "2022-01-01" },
		);
		await expect(next).toBeHidden();
		const held = await reopen();
		await expect(held.getByRole("alert")).toHaveText(STILL_HELD);
		await held.getByRole("button", { name: "Batal" }).click();
		await expect(held).toBeHidden();

		// The other Tenure ended, but its dates still overlap.
		await endAgain("Dedi Kurniawan", "2022-06-30");
		const overlap = await reopen();
		await expect(overlap.getByRole("alert")).toHaveText(OVERLAPS);
		await overlap.getByRole("button", { name: "Batal" }).click();
		await expect(overlap).toBeHidden();
	});

	test("hamlet head follows the region", async () => {
		// Read the Hamlet that the region test left without a head.
		await page.goto(REGION);
		const card = page
			.getByRole("region")
			.filter({ hasText: "Perlu dilengkapi" })
			.first();
		await expect(card).toBeVisible();
		const label = (await card.getAttribute("aria-label")) ?? "";
		const [term = "", ...rest] = label.split(" ");
		const hamlet = rest.join(" ");
		await expect(card.getByText(`Kepala ${term} belum tercatat`)).toBeVisible();

		await page.goto(GOVERNMENT);
		await page.getByRole("button", { name: "Tambah jabatan" }).click();
		const dialog = page.getByRole("dialog", { name: "Tambah jabatan" });
		await choose(dialog, "Jenis jabatan", `Kepala ${term}`);
		await choose(dialog, term, label);
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();
		await page.getByRole("tab", { name: "Jabatan" }).click();
		const position = page
			.getByRole("row")
			.filter({ hasText: `Kepala ${term} ${hamlet}` });
		await expect(position).toContainText("Belum terisi");
		await expect(position.getByText(`Kepala ${term} ${hamlet}`)).toBeVisible();
		await position
			.getByRole("button", { name: `Menu Kepala ${term} ${hamlet}` })
			.click();
		await expect(page.getByRole("menuitem", { name: "Ubah nama" })).toHaveCount(
			0,
		);
		await page.keyboard.press("Escape");

		// Still no holder on the Wilayah screen until a Tenure is recorded.
		await page.goto(REGION);
		await expect(
			page
				.getByRole("region", { name: label })
				.getByText(`Kepala ${term} belum tercatat`),
		).toBeVisible();

		await page.goto(GOVERNMENT);
		const recorded = await recordTenure(page, `Kepala ${term} ${hamlet}`, {
			newName: "Wayan Sudiarta",
		});
		await expect(recorded).toBeHidden();
		await page.goto(REGION);
		await expect(
			page
				.getByRole("region", { name: label })
				.getByText(`Kepala ${term}: Wayan Sudiarta`),
		).toBeVisible();
	});

	test("the government screen has no axe violations", async () => {
		await page.goto(GOVERNMENT);
		await expect(
			page.getByRole("heading", { name: "Perangkat desa", level: 2 }),
		).toBeVisible();
		for (const tab of [
			/^Menjabat/,
			/^Riwayat/,
			"Jabatan",
			"Daftar perangkat",
		]) {
			await page.getByRole("tab", { name: tab }).click();
			const result = await analyzeAxe(page);
			expect(result.violations).toEqual([]);
		}

		await page.getByRole("button", { name: "Catat masa jabatan" }).click();
		await expect(
			page.getByRole("dialog", { name: "Catat masa jabatan" }),
		).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("government edit, toggle, reorder and photo", async () => {
		await page.goto(GOVERNMENT);
		await page.getByRole("tab", { name: "Daftar perangkat" }).click();
		const row = page.getByRole("row", { name: /Budi Santoso/ });

		// Edit, with a photo.
		await row.getByRole("button", { name: "Menu Budi Santoso" }).click();
		await page.getByRole("menuitem", { name: "Ubah", exact: true }).click();
		const dialog = page.getByRole("dialog", { name: "Ubah perangkat desa" });
		await dialog.getByLabel("Nama lengkap").fill("Budi Santoso Putra");
		await dialog.getByLabel("NIPD (bila ada)").fill("1987");
		await dialog.locator('input[type="file"]').setInputFiles(PHOTO);
		await expect(dialog.getByText("Foto siap disimpan.")).toBeVisible({
			timeout: 60_000,
		});
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();
		const edited = page.getByRole("row", { name: /Budi Santoso Putra/ });
		await expect(edited).toContainText("NIPD 1987");
		await expect(edited.locator("img")).toBeVisible();

		await page.reload();
		await page.getByRole("tab", { name: "Daftar perangkat" }).click();
		await expect(edited.locator("img")).toBeVisible();

		// The photo can be dropped again.
		await edited
			.getByRole("button", { name: "Menu Budi Santoso Putra" })
			.click();
		await page.getByRole("menuitem", { name: "Ubah", exact: true }).click();
		await dialog.getByRole("button", { name: "Hapus foto" }).click();
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();
		await expect(edited.locator("img")).toHaveCount(0);

		// Toggle.
		await edited
			.getByRole("button", { name: "Menu Budi Santoso Putra" })
			.click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(edited).toContainText("Nonaktif");
		await edited
			.getByRole("button", { name: "Menu Budi Santoso Putra" })
			.click();
		await page.getByRole("menuitem", { name: "Aktifkan kembali" }).click();
		await expect(edited).toContainText("Aktif");
		await expect(edited).not.toContainText("Nonaktif");

		// A save whose refresh fails keeps the list and says so.
		const officials = /\/api\/admin\/officials(\?.*)?$/;
		await page.route(officials, (route) =>
			route.request().method() === "GET" ? route.abort() : route.fallback(),
		);
		await edited
			.getByRole("button", { name: "Menu Budi Santoso Putra" })
			.click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(
			page.getByText("Budi Santoso Putra dinonaktifkan.").last(),
		).toBeVisible();
		await expect(page.getByText("Daftar gagal dimuat ulang.")).toBeVisible();
		await expect(edited).toBeVisible();
		await page.unroute(officials);
		await page.getByRole("button", { name: "Muat ulang" }).click();
		await expect(page.getByText("Daftar gagal dimuat ulang.")).toHaveCount(0);
		await expect(edited).toContainText("Nonaktif");

		// Reorder positions.
		await page.getByRole("tab", { name: "Jabatan" }).click();
		const titles = page.locator("tbody tr td:first-child .font-medium");
		await expect(titles.nth(1)).toBeVisible();
		const [first, second] = await titles.allTextContents();
		await page.getByRole("button", { name: `Naikkan ${second}` }).click();
		await expect(titles.first()).toHaveText(second ?? "");
		await page.reload();
		await page.getByRole("tab", { name: "Jabatan" }).click();
		await expect(titles.first()).toHaveText(second ?? "");
		await expect(titles.nth(1)).toHaveText(first ?? "");
	});

	test("users screen shows the official label", async () => {
		const api = page.request;
		const me = (await (await api.get("/api/auth/me")).json()) as {
			csrf_token: string;
		};
		const headers = { "x-csrf-token": me.csrf_token };
		const sudo = await api.post("/api/auth/sudo", {
			headers,
			data: { password: VILLAGE_ADMIN_PASSWORD },
		});
		expect(sudo.ok()).toBeTruthy();
		const officials = (await (
			await api.get("/api/admin/officials")
		).json()) as {
			id: string;
			name: string;
		}[];
		const roles = (await (await api.get("/api/admin/roles")).json()) as {
			id: string;
			name: string;
		}[];
		const created = await api.post("/api/admin/users", {
			headers,
			data: {
				display_name: "Wayan Sudiarta",
				username: "wayan",
				role_id: roles.find((r) => r.name === "Administrator")?.id,
				official_id: officials.find((o) => o.name === "Wayan Sudiarta")?.id,
			},
		});
		expect(created.ok()).toBeTruthy();

		await page.goto(USERS);
		const row = page.getByRole("row", { name: /@wayan|wayan/i }).first();
		await expect(row).toContainText(/Wayan Sudiarta · Kepala /);
	});

	test("institution with ordered members", async () => {
		await page.goto(INSTITUTIONS);
		await expect(
			page.getByRole("heading", { name: "Lembaga desa", level: 2 }),
		).toBeVisible();

		await page.getByRole("button", { name: "Tambah lembaga" }).click();
		// The site seed already has the BPD, so this one is another Institution.
		await page.getByLabel("Nama lembaga").fill("Karang Taruna");
		await page.getByLabel("Singkatan").fill("KT");
		for (const [index, [name, role]] of [
			["Ani", "Ketua"],
			["Budi", "Wakil ketua"],
			["Citra", "Anggota"],
		].entries()) {
			await page.getByRole("button", { name: "Tambah pengurus" }).click();
			await page.getByLabel(`Nama pengurus ${index + 1}`).fill(name ?? "");
			await page.getByLabel(`Jabatan pengurus ${index + 1}`).fill(role ?? "");
		}
		await page.getByRole("button", { name: "Naikkan pengurus 3" }).click();
		const saved = page.waitForResponse(
			(res) => res.request().method() === "POST" && res.status() === 201,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await saved;
		await expect(page.getByText("Lembaga disimpan.")).toBeVisible();

		await page.reload();
		await page.getByRole("button", { name: /^Karang Taruna/ }).click();
		await expect(page.getByText("3 orang")).toBeVisible();
		for (const [index, name] of ["Ani", "Citra", "Budi"].entries()) {
			await expect(page.getByLabel(`Nama pengurus ${index + 1}`)).toHaveValue(
				name,
			);
		}

		await page.getByRole("button", { name: "Naikkan pengurus 3" }).click();
		await save(page);
		await page.reload();
		await page.getByRole("button", { name: /^Karang Taruna/ }).click();
		for (const [index, name] of ["Ani", "Budi", "Citra"].entries()) {
			await expect(page.getByLabel(`Nama pengurus ${index + 1}`)).toHaveValue(
				name,
			);
		}
		await expect(page.getByLabel("Jabatan pengurus 2")).toHaveValue(
			"Wakil ketua",
		);
	});

	test("the institutions screen has no axe violations", async () => {
		await page.goto(INSTITUTIONS);
		await expect(
			page.getByRole("heading", { name: "Lembaga desa", level: 2 }),
		).toBeVisible();
		await expect(page.getByLabel("Nama pengurus 1")).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});
	test("leaving institutions with unsaved members asks first", async () => {
		await page.goto(INSTITUTIONS);
		await expect(page.getByLabel("Nama pengurus 1")).toBeVisible();
		const unloadBlocked = () =>
			page.evaluate(() => {
				const event = new Event("beforeunload", { cancelable: true });
				window.dispatchEvent(event);
				return event.defaultPrevented;
			});
		expect(await unloadBlocked()).toBe(false);

		// A clean screen leaves without asking.
		let asked = false;
		const onDialog = (dialog: Dialog) => {
			asked = true;
			void dialog.dismiss();
		};
		page.on("dialog", onDialog);
		await page.getByRole("link", { name: "Wilayah" }).click();
		await expect(page).toHaveURL(new RegExp(`${REGION}$`));
		page.off("dialog", onDialog);
		expect(asked).toBe(false);

		await page.goto(INSTITUTIONS);
		await page.getByRole("button", { name: /^Karang Taruna/ }).click();
		await page.getByRole("button", { name: "Tambah pengurus" }).click();
		await page.getByLabel("Nama pengurus 4").fill("Dewi");
		expect(await unloadBlocked()).toBe(true);

		// Staying keeps the edit.
		const message = "Perubahan anggota belum disimpan. Tinggalkan halaman?";
		page.once("dialog", (dialog) => {
			expect(dialog.message()).toBe(message);
			void dialog.dismiss();
		});
		await page.getByRole("link", { name: "Wilayah" }).click();
		await expect(page).toHaveURL(new RegExp(`${INSTITUTIONS}$`));
		await expect(page.getByLabel("Nama pengurus 4")).toHaveValue("Dewi");

		// Leaving drops it.
		page.once("dialog", (dialog) => void dialog.accept());
		await page.getByRole("link", { name: "Wilayah" }).click();
		await expect(page).toHaveURL(new RegExp(`${REGION}$`));
		await page.goto(INSTITUTIONS);
		await expect(page.getByLabel("Nama pengurus 4")).toHaveCount(0);
	});

	test("institutions edit, reorder and delete", async () => {
		await page.goto(INSTITUTIONS);
		await page.getByRole("button", { name: "Tambah lembaga" }).click();
		await page.getByLabel("Nama lembaga").fill("LPM");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(page.getByText("Lembaga disimpan.")).toBeVisible();

		// Reorder: the new institution goes above Karang Taruna (the site seed's
		// Badan Permusyawaratan Desa stays first).
		const names = page.locator("button[aria-current] .truncate");
		await expect(names).toHaveText([
			"Badan Permusyawaratan Desa",
			"Karang Taruna",
			"LPM",
		]);
		await page.getByRole("button", { name: "Naikkan LPM" }).click();
		await expect(names).toHaveText([
			"Badan Permusyawaratan Desa",
			"LPM",
			"Karang Taruna",
		]);
		await page.reload();
		await expect(names).toHaveText([
			"Badan Permusyawaratan Desa",
			"LPM",
			"Karang Taruna",
		]);

		// Edit.
		await page.getByRole("button", { name: /^Karang Taruna/ }).click();
		await page.getByLabel("Singkatan").fill("KT-X");
		await page.getByLabel("Deskripsi").fill("Wadah kegiatan pemuda.");
		await save(page);
		await page.reload();
		await page.getByRole("button", { name: /^Karang Taruna/ }).click();
		await expect(page.getByLabel("Singkatan")).toHaveValue("KT-X");
		await expect(page.getByLabel("Deskripsi")).toHaveValue(
			"Wadah kegiatan pemuda.",
		);

		// Delete asks first.
		await page.getByRole("button", { name: /^LPM/ }).click();
		await page.getByRole("button", { name: "Hapus lembaga" }).click();
		const dialog = page.getByRole("dialog", { name: "Hapus lembaga" });
		await dialog.getByRole("button", { name: "Hapus", exact: true }).click();
		await expect(page.getByText("Lembaga dihapus.")).toBeVisible();
		await expect(names).toHaveText([
			"Badan Permusyawaratan Desa",
			"Karang Taruna",
		]);
	});

	test("editions on both scales", async () => {
		await page.goto(INDEKS_DESA);
		await expect(
			page.getByRole("heading", { name: "Indeks Desa", level: 2 }),
		).toBeVisible();

		await page.getByRole("button", { name: "Tambah edisi" }).click();
		const idm = page.getByRole("dialog", { name: "Tambah edisi" });
		await idm.getByLabel("Tahun", { exact: true }).fill("2022");
		await idm.getByLabel("Skor", { exact: true }).fill("0,7142");
		await choose(idm, "Status", "Maju");
		await expect(idm.getByLabel("Ketahanan Sosial")).toBeVisible();
		await expect(idm.getByLabel("Layanan Dasar")).toBeHidden();
		await idm.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(idm).toBeHidden();

		await page.getByRole("button", { name: "Tambah edisi" }).click();
		const current = page.getByRole("dialog", { name: "Tambah edisi" });
		await current.getByLabel("Tahun", { exact: true }).fill("2026");
		await current.getByLabel("Skor", { exact: true }).fill("72.48");
		await choose(current, "Status", "Berkembang");
		await expect(current.getByLabel("Layanan Dasar")).toBeVisible();
		await expect(current.getByLabel("Ketahanan Sosial")).toBeHidden();
		await current.getByLabel("Layanan Dasar").fill("65,5");
		await current.getByLabel("Tata Kelola Pemerintahan").fill("80");
		await current.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(current).toBeHidden();

		await page.reload();
		// The site seed holds 2024 and 2023, so the new ones sit around them.
		const rows = page.getByRole("row");
		await expect(rows.nth(1)).toContainText("2026");
		await expect(rows.nth(1)).toContainText("72,48");
		await expect(rows.nth(1)).toContainText("Berkembang");
		await expect(rows.nth(4)).toContainText("2022 · IDM");
		await expect(rows.nth(4)).toContainText("0,7142");
		await expect(rows.nth(4)).toContainText("Maju");

		// The newest edition is selected and shows the dimensions typed.
		await expect(page.getByText("Edisi 2026")).toBeVisible();
		await expect(
			page.getByRole("progressbar", { name: "Layanan Dasar" }),
		).toBeVisible();
		await expect(page.getByText("65,50")).toBeVisible();
		await expect(page.getByText("80,00")).toBeVisible();
	});

	test("the indeks desa screen has no axe violations", async () => {
		await page.goto(INDEKS_DESA);
		await expect(
			page.getByRole("heading", { name: "Indeks Desa", level: 2 }),
		).toBeVisible();
		await expect(page.getByText("2023 · IDM")).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("office is set by clicking the map", async () => {
		await page.goto(MAP);
		await expect(
			page.getByRole("heading", { name: "Peta desa", level: 2 }),
		).toBeVisible();
		const map = page.getByRole("region", { name: "Peta desa" });
		await expect(map.locator(".leaflet-tile-pane")).toBeAttached();
		await map.click();
		const latitude = page.getByLabel("Lintang", { exact: true });
		const longitude = page.getByLabel("Bujur", { exact: true });
		await expect(latitude).toHaveValue(/^-?\d+,\d+$/);
		const [lat, lng] = [
			await latitude.inputValue(),
			await longitude.inputValue(),
		];
		await save(page);
		await expect(page.getByText("Peta desa disimpan.")).toBeVisible();

		await page.reload();
		await expect(page.getByLabel("Lintang", { exact: true })).toHaveValue(lat);
		await expect(page.getByLabel("Bujur", { exact: true })).toHaveValue(lng);
	});

	test("facts are saved with a decimal comma", async () => {
		await page.goto(MAP);
		await page.getByLabel("Luas wilayah (km²)").fill("7,86");
		await page.getByLabel("Jarak ke kantor kecamatan (km)").fill("4,5");
		await page.getByLabel("Ketinggian (mdpl)").fill("120");
		await page.getByLabel("Batas utara").fill("Desa Tetangga");
		await save(page);
		await page.reload();
		await expect(page.getByLabel("Luas wilayah (km²)")).toHaveValue("7,86");
		await expect(page.getByLabel("Jarak ke kantor kecamatan (km)")).toHaveValue(
			"4,5",
		);
		await expect(page.getByLabel("Batas utara")).toHaveValue("Desa Tetangga");
	});

	test("boundary upload rejects a projected file", async () => {
		await page.goto(MAP);
		const drawn = page.locator(".leaflet-overlay-pane path");
		await expect(drawn).toHaveCount(1);
		const before = await drawn.getAttribute("d");
		expect(before).toBeTruthy();
		const picker = page.locator('input[type="file"]');
		await picker.setInputFiles(UTM);
		await expect(page.getByRole("alert")).toHaveText(
			"Koordinat berada di luar wilayah Indonesia.",
		);
		// The rejected file leaves the boundary the site seed drew in place.
		await expect(drawn).toHaveCount(1);
		await expect(drawn).toHaveAttribute("d", before ?? "");

		await picker.setInputFiles(POLYGON);
		await expect(page.getByText("Batas wilayah disimpan.")).toBeVisible();
		await expect(page.locator(".leaflet-overlay-pane path")).toHaveCount(1);
		await expect(
			page.getByRole("button", { name: "Hapus batas" }),
		).toBeVisible();

		// The upload bumped updated_at; saving the map straight after still works.
		await save(page);
		await expect(page.getByText("Peta desa disimpan.")).toBeVisible();
	});

	test("a stale map form does not overwrite a newer change", async () => {
		await page.goto(MAP);
		const north = page.getByLabel("Batas utara");
		await expect(north).toHaveValue("Desa Tetangga");

		// Another Administrator changes a fact while this form is open.
		const me = (await (await page.request.get("/api/auth/me")).json()) as {
			csrf_token: string;
		};
		type MapBody = {
			office: unknown;
			facts: { borders: Record<string, string | null> } & object;
			updated_at: string;
		};
		const current = (await (
			await page.request.get("/api/admin/village/map")
		).json()) as MapBody;
		const newer = await page.request.put("/api/admin/village/map", {
			headers: { "x-csrf-token": me.csrf_token },
			data: {
				office: current.office,
				facts: {
					...current.facts,
					borders: { ...current.facts.borders, north: "Desa Lain" },
				},
				updated_at: current.updated_at,
			},
		});
		expect(newer.ok()).toBeTruthy();

		// A focus refetch brings the newer map into the cache, not the form.
		const refetched = page.waitForResponse(
			(res) =>
				res.request().method() === "GET" &&
				res.url().endsWith("/api/admin/village/map") &&
				res.ok(),
		);
		await page.evaluate(() =>
			document.dispatchEvent(new Event("visibilitychange", { bubbles: true })),
		);
		await refetched;
		await expect(north).toHaveValue("Desa Tetangga");

		await north.fill("Desa Lama");
		const refused = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 409,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await refused;
		await expect(
			page.getByText("Data sudah diubah orang lain. Muat ulang halaman."),
		).toBeVisible();
		const stored = (await (
			await page.request.get("/api/admin/village/map")
		).json()) as MapBody;
		expect(stored.facts.borders.north).toBe("Desa Lain");
	});

	test("deleting the boundary does not refresh a stale form's token", async () => {
		await page.goto(MAP);
		const north = page.getByLabel("Batas utara");
		await expect(north).toHaveValue("Desa Lain");

		// Another Administrator changes a fact while this form is open.
		const me = (await (await page.request.get("/api/auth/me")).json()) as {
			csrf_token: string;
		};
		type MapBody = {
			office: unknown;
			facts: { borders: Record<string, string | null> } & object;
			updated_at: string;
		};
		const current = (await (
			await page.request.get("/api/admin/village/map")
		).json()) as MapBody;
		const newer = await page.request.put("/api/admin/village/map", {
			headers: { "x-csrf-token": me.csrf_token },
			data: {
				office: current.office,
				facts: {
					...current.facts,
					borders: { ...current.facts.borders, north: "Desa Baru" },
				},
				updated_at: current.updated_at,
			},
		});
		expect(newer.ok()).toBeTruthy();

		// The delete bumps the token; the form must not adopt it over old facts.
		await page.getByRole("button", { name: "Hapus batas" }).click();
		await expect(page.getByText("Batas wilayah dihapus.")).toBeVisible();

		await north.fill("Desa Lama");
		const refused = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 409,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await refused;
		await expect(
			page.getByText("Data sudah diubah orang lain. Muat ulang halaman."),
		).toBeVisible();
		const stored = (await (
			await page.request.get("/api/admin/village/map")
		).json()) as MapBody;
		expect(stored.facts.borders.north).toBe("Desa Baru");

		// Put the boundary back for the tests that follow.
		await page.reload();
		await page.locator('input[type="file"]').setInputFiles(POLYGON);
		await expect(page.getByText("Batas wilayah disimpan.")).toBeVisible();
		await expect(page.locator(".leaflet-overlay-pane path")).toHaveCount(1);
	});

	test("landmark added from the map", async () => {
		await page.goto(MAP);
		await expect(page.locator(".leaflet-overlay-pane path")).toHaveCount(1);
		await page.getByRole("button", { name: "Tambah titik penting" }).click();
		const dialog = page.getByRole("dialog", { name: "Tambah titik penting" });
		await dialog.getByLabel("Nama", { exact: true }).fill("SDN 1 Cikadu");
		await choose(dialog, "Kategori", "Pendidikan");
		await dialog.getByRole("button", { name: "Pilih di peta" }).click();
		await expect(dialog).toBeHidden();
		await page.getByRole("region", { name: "Peta desa" }).click();
		await expect(dialog).toBeVisible();
		await expect(dialog.getByLabel("Nama", { exact: true })).toHaveValue(
			"SDN 1 Cikadu",
		);
		await expect(dialog.getByLabel("Lintang")).toHaveValue(/^-?\d+,\d+$/);
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();

		const row = page.getByRole("row", { name: /SDN 1 Cikadu/ });
		await expect(row).toContainText("Pendidikan");
		await expect(row).toContainText("Aktif");
		await row.getByRole("button", { name: "Menu SDN 1 Cikadu" }).click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(row).toContainText("Nonaktif");
	});

	test("the map screen has no axe violations", async () => {
		await page.goto(MAP);
		await expect(
			page.getByRole("heading", { name: "Peta desa", level: 2 }),
		).toBeVisible();
		await expect(page.getByRole("row", { name: /SDN 1 Cikadu/ })).toBeVisible();
		await expect(page.locator(".leaflet-overlay-pane path")).toHaveCount(1);
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});
});
