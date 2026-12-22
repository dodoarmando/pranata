import { resolve } from "node:path";
import {
	type Dialog,
	expect,
	type Locator,
	type Page,
	test,
} from "@playwright/test";
import { getReorderPositionsUrl } from "../src/api/generated/government/government";
import { getReorderInstitutionsUrl } from "../src/api/generated/institutions/institutions";
import type { RegionTree, VillageMap } from "../src/api/generated/model";
import {
	getDeactivateRegionUnitUrl,
	getGetRegionTreeUrl,
} from "../src/api/generated/region/region";
import {
	getGetVillageMapUrl,
	getPutVillageMapUrl,
} from "../src/api/generated/village-map/village-map";
import { unitNumber } from "../src/lib/region-labels";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	type Api,
	aHamlet,
	aLandmark,
	anInstitution,
	anOfficial,
	aPosition,
	aRegionChild,
	aRole,
	arrange,
	aTenure,
	aUser,
	removeEditions,
	sessionFile,
	setBoundary,
	setVillageMap,
	setVillageProfile,
	setVillageSettings,
	tag,
} from "./helpers/arrange";
import { SEED } from "./seed/site-seed";

// Village screens of R1-B.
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

// The years "editions on both scales" records, beside the seed's 2023 and 2024.
const EDITION_YEARS = [2022, 2026];

// Every test starts signed in as the village Administrator (auth.setup.ts) and
// sets up what it reads, so none depends on another.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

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

// Waits for the order to be stored, so a reload does not cut the request off.
function waitForReorder(page: Page, path: string) {
	return page.waitForResponse(
		(res) =>
			res.request().method() === "PUT" &&
			new URL(res.url()).pathname === path &&
			res.ok(),
	);
}

// RW numbers are unique in the whole Village, so a test takes one above all.
async function freeRwNumber(api: Api): Promise<number> {
	const tree = await api.get<RegionTree>(getGetRegionTreeUrl());
	const taken = tree.hamlets.flatMap((h) => h.rws.map((rw) => rw.number));
	return Math.max(0, ...taken) + 1;
}

// A Hamlet of its own with an RW and its RT 001 and 002, and its card on the
// Wilayah screen. Needs the RW level (setVillageSettings).
async function aRegionBranch(page: Page, api: Api) {
	const hamlet = await aHamlet(api, `II Melur ${tag()}`);
	const number = await freeRwNumber(api);
	const rw = await aRegionChild(api, hamlet.id, number);
	const rts = [
		await aRegionChild(api, rw.id, 1),
		await aRegionChild(api, rw.id, 2),
	] as const;
	const card = page.getByRole("region", { name: `Dusun ${hamlet.name}` });
	return { rts, card, rwName: `RW ${unitNumber(number)}` };
}

// The tab's number is the number of rows under it (one more row is the header).
async function expectTabToCountRows(page: Page, name: "Menjabat" | "Riwayat") {
	await expect(async () => {
		const tab = page.getByRole("tab", { name: new RegExp(`^${name}`) });
		const rows = await page.getByRole("tabpanel").getByRole("row").count();
		expect(await tab.textContent()).toContain(`(${rows - 1})`);
	}).toPass();
}

test.describe("village", () => {
	test.beforeEach(async ({ context }) => {
		await context.route(TILE_HOSTS, (route) =>
			route.fulfill({ contentType: "image/png", body: TILE }),
		);
	});

	test("settings are saved and shown back", async ({ page }) => {
		await setVillageSettings(await arrange(page.request));
		await page.goto(SETTINGS);
		await expect(
			page.getByRole("heading", { name: "Pengaturan desa", level: 2 }),
		).toBeVisible();

		await page.getByRole("button", { name: "Banjar", exact: true }).click();
		await page.getByLabel("Warna utama").fill("#7A1F2B");
		// The office opens Monday to Friday (setVillageSettings): closing
		// Wednesday and opening Saturday are the changes. An unticked day opens
		// with the default hours.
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

	test("a light colour warns before saving", async ({ page }) => {
		await setVillageSettings(await arrange(page.request));
		await page.goto(SETTINGS);
		await page.getByLabel("Warna utama").fill("#FFD500");
		await expect(page.getByText(CONTRAST_COPY)).toBeVisible();
		await expect(
			page.getByRole("button", { name: "Simpan", exact: true }),
		).toBeDisabled();
	});

	test("the settings screen has no axe violations", async ({ page }) => {
		await setVillageSettings(await arrange(page.request));
		await page.goto(SETTINGS);
		await expect(
			page.getByRole("heading", { name: "Pengaturan desa", level: 2 }),
		).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("missions keep their order", async ({ page }) => {
		// No missions yet, so the three added here are the list.
		await setVillageProfile(await arrange(page.request), {
			vision: null,
			missions: [],
			rpjmdes: null,
		});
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

	test("the profile screen has no axe violations", async ({ page }) => {
		await setVillageProfile(await arrange(page.request), SEED.profile);
		await page.goto(PROFILE);
		await expect(page.getByText("Visi & misi", { exact: true })).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("build and prune the region tree", async ({ page }) => {
		const api = await arrange(page.request);
		await setVillageSettings(api);
		const rwNumber = await freeRwNumber(api);
		const rwName = `RW ${unitNumber(rwNumber)}`;
		const name = `I Cikadu ${tag()}`;
		await page.goto(REGION);
		await expect(
			page.getByRole("heading", { name: "Wilayah", level: 2 }),
		).toBeVisible();
		const term = "Dusun";
		const addHamlet = page.getByRole("button", { name: `Tambah ${term}` });

		await addHamlet.click();
		await page.getByLabel(`Nama ${term}`).fill(name);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		const card = page.getByRole("region", { name: `${term} ${name}` });
		await expect(card).toBeVisible();
		await expect(card.getByText("Perlu dilengkapi")).toBeVisible();

		await card.getByRole("button", { name: "Tambah RW" }).click();
		await page.getByLabel("Nomor").fill(String(rwNumber));
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(card.getByText(rwName)).toBeVisible();

		for (const number of ["1", "2"]) {
			await card.getByRole("button", { name: "Tambah RT" }).click();
			await page.getByLabel("Nomor").fill(number);
			await page.getByRole("button", { name: "Simpan", exact: true }).click();
			await expect(card.getByText(`RT 00${number}`)).toBeVisible();
		}

		await card
			.getByRole("button", { name: `RT 002 di ${rwName}`, exact: true })
			.click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(card.getByText("RT 002 nonaktif")).toBeVisible();
		// The RT menu may still be closing; opening the RW menu now would leave
		// two "Ubah nomor" items on the page.
		await expect(page.getByRole("menu")).toHaveCount(0);

		await card.getByRole("button", { name: `Menu ${rwName}` }).click();
		await expect(
			page.getByRole("menuitem", { name: "Ubah nomor" }),
		).toBeVisible();
		await expect(page.getByRole("menuitem", { name: "Hapus" })).toHaveCount(0);
		await page.keyboard.press("Escape");
	});

	test("rt badges name their rw", async ({ page }) => {
		const api = await arrange(page.request);
		await setVillageSettings(api);
		const { rts, card, rwName } = await aRegionBranch(page, api);
		await api.post(getDeactivateRegionUnitUrl(rts[1].id));
		await page.goto(REGION);
		await expect(
			card.getByRole("button", { name: `RT 001 di ${rwName}`, exact: true }),
		).toBeVisible();
		await expect(
			card.getByRole("button", { name: `RT 002 nonaktif di ${rwName}` }),
		).toBeVisible();
		await expect(
			card.getByRole("button", { name: "RT 001", exact: true }),
		).toHaveCount(0);
	});

	test("delete asks for confirmation", async ({ page }) => {
		const api = await arrange(page.request);
		await setVillageSettings(api);
		const { card, rwName } = await aRegionBranch(page, api);
		await page.goto(REGION);
		await card.getByRole("button", { name: "Tambah RT" }).click();
		await page.getByLabel("Nomor").fill("3");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		const badge = card.getByRole("button", { name: `RT 003 di ${rwName}` });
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

	test("the region screen has no axe violations", async ({ page }) => {
		const api = await arrange(page.request);
		await setVillageSettings(api);
		const { card } = await aRegionBranch(page, api);
		await page.goto(REGION);
		await expect(
			page.getByRole("heading", { name: "Wilayah", level: 2 }),
		).toBeVisible();
		await expect(card).toBeVisible();
		await page.getByRole("button", { name: "Tambah Dusun" }).click();
		await expect(page.getByRole("dialog")).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("record and end a tenure", async ({ page }) => {
		const suffix = tag();
		const position = `Kaur Umum ${suffix}`;
		const holder = `Budi Santoso ${suffix}`;
		await page.goto(GOVERNMENT);
		await expect(
			page.getByRole("heading", { name: "Perangkat desa", level: 2 }),
		).toBeVisible();

		await page.getByRole("button", { name: "Tambah jabatan" }).click();
		const added = page.getByRole("dialog", { name: "Tambah jabatan" });
		await added.getByLabel("Nama jabatan").fill(position);
		await added.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(added).toBeHidden();
		const recorded = await recordTenure(page, position, {
			newName: holder,
		});
		await expect(recorded).toBeHidden();
		const row = page.getByRole("row", { name: new RegExp(holder) });
		await expect(row).toContainText(position);
		await expect(row).toContainText("Tanpa NIPD");
		await expect(row).toContainText("Definitif");
		await expectTabToCountRows(page, "Menjabat");

		// The Position is held, so a second Official cannot take it.
		await page.getByRole("button", { name: "Catat masa jabatan" }).click();
		const second = page.getByRole("dialog", { name: "Catat masa jabatan" });
		await choose(
			second,
			"Jabatan",
			new RegExp(`^${position} · dipegang ${holder}`),
		);
		await choose(second, "Perangkat desa", "Tambah perangkat desa baru…");
		const nested = page.getByRole("dialog", { name: "Tambah perangkat desa" });
		await nested.getByLabel("Nama lengkap").fill(`Siti Aminah ${suffix}`);
		await nested.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(nested).toBeHidden();
		await second.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(second.getByRole("alert")).toHaveText(
			"Jabatan ini masih dipegang. Akhiri dulu masa jabatannya.",
		);
		await second.getByRole("button", { name: "Batal" }).click();
		await expect(second).toBeHidden();

		await page
			.getByRole("button", { name: `Menu ${holder}, ${position}` })
			.click();
		await page.getByRole("menuitem", { name: "Akhiri masa jabatan" }).click();
		const end = page.getByRole("dialog", { name: "Akhiri masa jabatan" });
		await end.getByRole("button", { name: "Akhiri", exact: true }).click();
		await expect(end).toBeHidden();

		await page.getByRole("tab", { name: /^Riwayat/ }).click();
		await expect(row).toBeVisible();
		await expectTabToCountRows(page, "Riwayat");
		await page.getByRole("tab", { name: /^Menjabat/ }).click();
		await expect(page.getByText(holder)).toHaveCount(0);
	});

	test("an ended tenure can be reopened", async ({ page }) => {
		const suffix = tag();
		const position = `Bendahara ${suffix}`;
		const rina = `Rina Pertiwi ${suffix}`;
		const dedi = `Dedi Kurniawan ${suffix}`;
		await page.goto(GOVERNMENT);
		await page.getByRole("button", { name: "Tambah jabatan" }).click();
		const added = page.getByRole("dialog", { name: "Tambah jabatan" });
		await added.getByLabel("Nama jabatan").fill(position);
		await added.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(added).toBeHidden();

		// Past dates keep the scenario independent of today.
		const recorded = await recordTenure(
			page,
			position,
			{ newName: rina },
			{ start: "2020-01-01", end: "2021-12-31" },
		);
		await expect(recorded).toBeHidden();

		const reopen = async () => {
			await page.getByRole("tab", { name: /^Riwayat/ }).click();
			await page
				.getByRole("button", { name: `Menu ${rina}, ${position}` })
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
				.getByRole("button", { name: `Menu ${name}, ${position}` })
				.click();
			await page.getByRole("menuitem", { name: "Akhiri masa jabatan" }).click();
			const end = page.getByRole("dialog", { name: "Akhiri masa jabatan" });
			await end.getByLabel("Tanggal berakhir").fill(on);
			await end.getByRole("button", { name: "Akhiri", exact: true }).click();
			await expect(end).toBeHidden();
		};

		// Nothing else holds the Position, so the Tenure runs again.
		await expect(await reopen()).toBeHidden();
		await page.getByRole("tab", { name: /^Menjabat/ }).click();
		await expect(
			page.getByRole("row", { name: new RegExp(rina) }),
		).toBeVisible();
		await endAgain(rina, "2021-12-31");

		// Someone else now holds the Position.
		const next = await recordTenure(
			page,
			position,
			{ newName: dedi },
			{ start: "2022-01-01" },
		);
		await expect(next).toBeHidden();
		const held = await reopen();
		await expect(held.getByRole("alert")).toHaveText(STILL_HELD);
		await held.getByRole("button", { name: "Batal" }).click();
		await expect(held).toBeHidden();

		// The other Tenure ended, but its dates still overlap.
		await endAgain(dedi, "2022-06-30");
		const overlap = await reopen();
		await expect(overlap.getByRole("alert")).toHaveText(OVERLAPS);
		await overlap.getByRole("button", { name: "Batal" }).click();
		await expect(overlap).toBeHidden();
	});

	test("hamlet head follows the region", async ({ page }) => {
		const api = await arrange(page.request);
		await setVillageSettings(api);
		const term = "Dusun";
		const { name: hamlet } = await aHamlet(api, `Krajan ${tag()}`);
		const label = `${term} ${hamlet}`;
		const holder = `Wayan Sudiarta ${tag()}`;
		await page.goto(REGION);
		const card = page.getByRole("region", { name: label });
		await expect(card.getByText("Perlu dilengkapi")).toBeVisible();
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
			newName: holder,
		});
		await expect(recorded).toBeHidden();
		await page.goto(REGION);
		await expect(
			page
				.getByRole("region", { name: label })
				.getByText(`Kepala ${term}: ${holder}`),
		).toBeVisible();
	});

	test("the government screen has no axe violations", async ({ page }) => {
		// A running and an ended Tenure, so both tables have a row of their own.
		const api = await arrange(page.request);
		const suffix = tag();
		const position = await aPosition(api, {
			kind: "other",
			name: `Kaur Tata Usaha ${suffix}`,
		});
		const former = await anOfficial(api, `Joko Lama ${suffix}`);
		const holder = await anOfficial(api, `Joko Baru ${suffix}`);
		await aTenure(api, {
			positionId: position.id,
			officialId: former.id,
			startsOn: "2018-01-01",
			endsOn: "2019-12-31",
		});
		await aTenure(api, {
			positionId: position.id,
			officialId: holder.id,
			startsOn: "2020-01-01",
		});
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

	test("government edit, toggle, reorder and photo", async ({ page }) => {
		const api = await arrange(page.request);
		const suffix = tag();
		const { name } = await anOfficial(api, `Budi Santoso ${suffix}`);
		const renamed = `${name} Putra`;
		// Two Positions of this test's own, listed in the order made.
		const [upper, lower] = [`Kaur Umum ${suffix}`, `Kaur Tani ${suffix}`];
		await aPosition(api, { kind: "other", name: upper });
		await aPosition(api, { kind: "other", name: lower });
		await page.goto(GOVERNMENT);
		await page.getByRole("tab", { name: "Daftar perangkat" }).click();
		const row = page.getByRole("row", { name: new RegExp(name) });

		// Edit, with a photo.
		await row.getByRole("button", { name: `Menu ${name}` }).click();
		await page.getByRole("menuitem", { name: "Ubah", exact: true }).click();
		const dialog = page.getByRole("dialog", { name: "Ubah perangkat desa" });
		await dialog.getByLabel("Nama lengkap").fill(renamed);
		await dialog.getByLabel("NIPD (bila ada)").fill("1987");
		await dialog.locator('input[type="file"]').setInputFiles(PHOTO);
		await expect(dialog.getByText("Foto siap disimpan.")).toBeVisible({
			timeout: 60_000,
		});
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();
		const edited = page.getByRole("row", { name: new RegExp(renamed) });
		await expect(edited).toContainText("NIPD 1987");
		await expect(edited.locator("img")).toBeVisible();

		await page.reload();
		await page.getByRole("tab", { name: "Daftar perangkat" }).click();
		await expect(edited.locator("img")).toBeVisible();

		// The photo can be dropped again.
		await edited.getByRole("button", { name: `Menu ${renamed}` }).click();
		await page.getByRole("menuitem", { name: "Ubah", exact: true }).click();
		await dialog.getByRole("button", { name: "Hapus foto" }).click();
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();
		await expect(edited.locator("img")).toHaveCount(0);

		// Toggle.
		await edited.getByRole("button", { name: `Menu ${renamed}` }).click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(edited).toContainText("Nonaktif");
		await edited.getByRole("button", { name: `Menu ${renamed}` }).click();
		await page.getByRole("menuitem", { name: "Aktifkan kembali" }).click();
		await expect(edited).toContainText("Aktif");
		await expect(edited).not.toContainText("Nonaktif");

		// A save whose refresh fails keeps the list and says so.
		const officials = /\/api\/admin\/officials(\?.*)?$/;
		await page.route(officials, (route) =>
			route.request().method() === "GET" ? route.abort() : route.fallback(),
		);
		await edited.getByRole("button", { name: `Menu ${renamed}` }).click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(
			page.getByText(`${renamed} dinonaktifkan.`).last(),
		).toBeVisible();
		await expect(page.getByText("Daftar gagal dimuat ulang.")).toBeVisible();
		await expect(edited).toBeVisible();
		await page.unroute(officials);
		await page.getByRole("button", { name: "Muat ulang" }).click();
		await expect(page.getByText("Daftar gagal dimuat ulang.")).toHaveCount(0);
		await expect(edited).toContainText("Nonaktif");

		// Reorder positions: only the two of this test, among themselves.
		await page.getByRole("tab", { name: "Jabatan" }).click();
		const titles = page.locator("tbody tr td:first-child .font-medium");
		const order = async () =>
			(await titles.allTextContents()).filter(
				(title) => title === upper || title === lower,
			);
		await expect.poll(order).toEqual([upper, lower]);
		const reordered = waitForReorder(page, getReorderPositionsUrl());
		await page.getByRole("button", { name: `Naikkan ${lower}` }).click();
		await reordered;
		await expect.poll(order).toEqual([lower, upper]);
		await page.reload();
		await page.getByRole("tab", { name: "Jabatan" }).click();
		await expect.poll(order).toEqual([lower, upper]);
	});

	test("users screen shows the official label", async ({ page }) => {
		const api = await arrange(page.request);
		await setVillageSettings(api);
		await api.sudo(ADMINISTRATORS.village.password);
		const suffix = tag();
		const hamlet = await aHamlet(api, `Suka ${suffix}`);
		const head = await aPosition(api, {
			kind: "hamlet_head",
			hamlet_id: hamlet.id,
		});
		const official = await anOfficial(api, `Wayan Sudiarta ${suffix}`);
		await aTenure(api, {
			positionId: head.id,
			officialId: official.id,
			startsOn: "2024-01-01",
		});
		const role = await aRole(api, `Peninjau Desa ${suffix}`, ["audit.read"]);
		const user = await aUser(api, {
			username: `wayan-${suffix}`,
			displayName: official.name,
			roleId: role.id,
			officialId: official.id,
		});

		await page.goto(USERS);
		const row = page.getByRole("row", { name: new RegExp(user.username) });
		await expect(row).toContainText(`${official.name} · ${head.title}`);
	});

	test("institution with ordered members", async ({ page }) => {
		const name = `Karang Taruna ${tag()}`;
		await page.goto(INSTITUTIONS);
		await expect(
			page.getByRole("heading", { name: "Lembaga desa", level: 2 }),
		).toBeVisible();

		await page.getByRole("button", { name: "Tambah lembaga" }).click();
		await page.getByLabel("Nama lembaga").fill(name);
		await page.getByLabel("Singkatan").fill("KT");
		for (const [index, [member, role]] of [
			["Ani", "Ketua"],
			["Budi", "Wakil ketua"],
			["Citra", "Anggota"],
		].entries()) {
			await page.getByRole("button", { name: "Tambah pengurus" }).click();
			await page.getByLabel(`Nama pengurus ${index + 1}`).fill(member ?? "");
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
		await page.getByRole("button", { name: new RegExp(`^${name}`) }).click();
		await expect(
			page.getByRole("button", { name: new RegExp(`^${name}`) }),
		).toContainText("3 orang");
		for (const [index, member] of ["Ani", "Citra", "Budi"].entries()) {
			await expect(page.getByLabel(`Nama pengurus ${index + 1}`)).toHaveValue(
				member,
			);
		}

		await page.getByRole("button", { name: "Naikkan pengurus 3" }).click();
		await save(page);
		await page.reload();
		await page.getByRole("button", { name: new RegExp(`^${name}`) }).click();
		for (const [index, member] of ["Ani", "Budi", "Citra"].entries()) {
			await expect(page.getByLabel(`Nama pengurus ${index + 1}`)).toHaveValue(
				member,
			);
		}
		await expect(page.getByLabel("Jabatan pengurus 2")).toHaveValue(
			"Wakil ketua",
		);
	});

	test("the institutions screen has no axe violations", async ({ page }) => {
		const institution = await anInstitution(
			await arrange(page.request),
			`Karang Taruna ${tag()}`,
			[
				{ name: "Ani", role: "Ketua" },
				{ name: "Budi", role: "Wakil ketua" },
				{ name: "Citra", role: "Anggota" },
			],
		);
		const listed = page.getByRole("button", {
			name: new RegExp(`^${institution.name}`),
		});
		await page.goto(INSTITUTIONS);
		await expect(
			page.getByRole("heading", { name: "Lembaga desa", level: 2 }),
		).toBeVisible();
		await listed.click();
		await expect(page.getByLabel("Nama pengurus 3")).toHaveValue("Citra");
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("leaving institutions with unsaved members asks first", async ({
		page,
	}) => {
		const institution = await anInstitution(
			await arrange(page.request),
			`Karang Taruna ${tag()}`,
			[
				{ name: "Ani", role: "Ketua" },
				{ name: "Budi", role: "Wakil ketua" },
				{ name: "Citra", role: "Anggota" },
			],
		);
		const listed = page.getByRole("button", {
			name: new RegExp(`^${institution.name}`),
		});
		await page.goto(INSTITUTIONS);
		await listed.click();
		await expect(page.getByLabel("Nama pengurus 3")).toHaveValue("Citra");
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
		await listed.click();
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

	test("institutions edit, reorder and delete", async ({ page }) => {
		const suffix = tag();
		const { name: older } = await anInstitution(
			await arrange(page.request),
			`Karang Taruna ${suffix}`,
		);
		const newer = `LPM ${suffix}`;
		await page.goto(INSTITUTIONS);
		await page.getByRole("button", { name: "Tambah lembaga" }).click();
		await page.getByLabel("Nama lembaga").fill(newer);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(page.getByText("Lembaga disimpan.")).toBeVisible();

		// Reorder: the new Institution goes above the one made before it.
		const names = page.locator("button[aria-current] .truncate");
		const order = async () =>
			(await names.allTextContents()).filter(
				(name) => name === older || name === newer,
			);
		await expect.poll(order).toEqual([older, newer]);
		const reordered = waitForReorder(page, getReorderInstitutionsUrl());
		await page.getByRole("button", { name: `Naikkan ${newer}` }).click();
		await reordered;
		await expect.poll(order).toEqual([newer, older]);
		// One place up, not to the top: the seed's Institution stays first.
		const seeded = SEED.government.institution.name;
		await expect(names.first()).toHaveText(seeded);
		await page.reload();
		await expect.poll(order).toEqual([newer, older]);
		await expect(names.first()).toHaveText(seeded);

		// Edit.
		await page.getByRole("button", { name: new RegExp(`^${older}`) }).click();
		await page.getByLabel("Singkatan").fill("KT-X");
		await page.getByLabel("Deskripsi").fill("Wadah kegiatan pemuda.");
		await save(page);
		await page.reload();
		await page.getByRole("button", { name: new RegExp(`^${older}`) }).click();
		await expect(page.getByLabel("Singkatan")).toHaveValue("KT-X");
		await expect(page.getByLabel("Deskripsi")).toHaveValue(
			"Wadah kegiatan pemuda.",
		);

		// Delete asks first.
		await page.getByRole("button", { name: new RegExp(`^${newer}`) }).click();
		await page.getByRole("button", { name: "Hapus lembaga" }).click();
		const dialog = page.getByRole("dialog", { name: "Hapus lembaga" });
		await dialog.getByRole("button", { name: "Hapus", exact: true }).click();
		await expect(page.getByText("Lembaga dihapus.")).toBeVisible();
		await expect.poll(order).toEqual([older]);
	});

	test.describe("recording editions", () => {
		// Also after a failure: the public site shows every Edition there is.
		test.afterEach(async ({ page }) => {
			await removeEditions(await arrange(page.request), EDITION_YEARS);
		});

		test("editions on both scales", async ({ page }) => {
			await removeEditions(await arrange(page.request), EDITION_YEARS);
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
			await current
				.getByRole("button", { name: "Simpan", exact: true })
				.click();
			await expect(current).toBeHidden();

			await page.reload();
			// The site seed holds 2024 and 2023, so the new ones sit around them.
			const rows = page.getByRole("row");
			const current2026 = rows.filter({ hasText: "2026" });
			await expect(current2026).toContainText("72,48");
			await expect(current2026).toContainText("Berkembang");
			const idm2022 = rows.filter({ hasText: "2022 · IDM" });
			await expect(idm2022).toContainText("0,7142");
			await expect(idm2022).toContainText("Maju");
			const years = async () =>
				(await rows.allTextContents()).flatMap(
					(text) => /20(22|23|24|26)/.exec(text)?.[0] ?? [],
				);
			await expect.poll(years).toEqual(["2026", "2024", "2023", "2022"]);

			// The newest edition is selected and shows the dimensions typed.
			await expect(page.getByText("Edisi 2026")).toBeVisible();
			await expect(
				page.getByRole("progressbar", { name: "Layanan Dasar" }),
			).toBeVisible();
			await expect(page.getByText("65,50")).toBeVisible();
			await expect(page.getByText("80,00")).toBeVisible();
		});
	});

	test("the indeks desa screen has no axe violations", async ({ page }) => {
		await page.goto(INDEKS_DESA);
		await expect(
			page.getByRole("heading", { name: "Indeks Desa", level: 2 }),
		).toBeVisible();
		await expect(page.getByText("2023 · IDM")).toBeVisible();
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});

	test("office is set by clicking the map", async ({ page }) => {
		const api = await arrange(page.request);
		await setBoundary(api);
		// No office yet, so the coordinates the click fills in are new.
		await setVillageMap(api, { office: null });
		await page.goto(MAP);
		await expect(
			page.getByRole("heading", { name: "Peta desa", level: 2 }),
		).toBeVisible();
		const map = page.getByRole("region", { name: "Peta desa" });
		await expect(map.locator(".leaflet-tile-pane")).toBeAttached();
		const latitude = page.getByLabel("Lintang", { exact: true });
		await expect(latitude).toHaveValue("");
		await map.click();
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

	test("facts are saved with a decimal comma", async ({ page }) => {
		// The seed's facts, so each value typed here is a change.
		await setVillageMap(await arrange(page.request));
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

	test("boundary upload rejects a projected file", async ({ page }) => {
		await setBoundary(await arrange(page.request));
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
		// The rejected file leaves the boundary drawn before it in place.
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

	test("a stale map form does not overwrite a newer change", async ({
		page,
	}) => {
		const api = await arrange(page.request);
		await setBoundary(api);
		await setVillageMap(api, { north: "Desa Tetangga" });
		await page.goto(MAP);
		const north = page.getByLabel("Batas utara");
		await expect(north).toHaveValue("Desa Tetangga");

		// Another Administrator changes a fact while this form is open.
		const current = await api.get<VillageMap>(getGetVillageMapUrl());
		await api.put(getPutVillageMapUrl(), {
			office: current.office,
			facts: {
				...current.facts,
				borders: { ...current.facts.borders, north: "Desa Lain" },
			},
			updated_at: current.updated_at,
		});

		// A focus refetch brings the newer map into the cache, not the form.
		const refetched = page.waitForResponse(
			(res) =>
				res.request().method() === "GET" &&
				res.url().endsWith(getGetVillageMapUrl()) &&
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
		const stored = await api.get<VillageMap>(getGetVillageMapUrl());
		expect(stored.facts.borders?.north).toBe("Desa Lain");
	});

	test("deleting the boundary does not refresh a stale form's token", async ({
		page,
	}) => {
		const api = await arrange(page.request);
		await setBoundary(api);
		await setVillageMap(api, { north: "Desa Lain" });
		await page.goto(MAP);
		const north = page.getByLabel("Batas utara");
		await expect(north).toHaveValue("Desa Lain");

		// Another Administrator changes a fact while this form is open.
		const current = await api.get<VillageMap>(getGetVillageMapUrl());
		await api.put(getPutVillageMapUrl(), {
			office: current.office,
			facts: {
				...current.facts,
				borders: { ...current.facts.borders, north: "Desa Baru" },
			},
			updated_at: current.updated_at,
		});

		// The delete bumps the token; the form must not adopt it over old facts.
		await page.getByRole("button", { name: "Hapus batas" }).click();
		await expect(page.getByText("Batas wilayah dihapus.")).toBeVisible();
		const drawn = page.locator(".leaflet-overlay-pane path");
		await expect(drawn).toHaveCount(0);

		await north.fill("Desa Lama");
		const refused = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 409,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await refused;
		await expect(
			page.getByText("Data sudah diubah orang lain. Muat ulang halaman."),
		).toBeVisible();
		const stored = await api.get<VillageMap>(getGetVillageMapUrl());
		expect(stored.facts.borders?.north).toBe("Desa Baru");

		// An upload onto a map with no boundary draws it.
		await page.reload();
		await expect(north).toHaveValue("Desa Baru");
		await expect(drawn).toHaveCount(0);
		await page.locator('input[type="file"]').setInputFiles(POLYGON);
		await expect(page.getByText("Batas wilayah disimpan.")).toBeVisible();
		await expect(drawn).toHaveCount(1);
	});

	test("landmark added from the map", async ({ page }) => {
		await setBoundary(await arrange(page.request));
		const name = `SDN 1 Cikadu ${tag()}`;
		await page.goto(MAP);
		await expect(page.locator(".leaflet-overlay-pane path")).toHaveCount(1);
		await page.getByRole("button", { name: "Tambah titik penting" }).click();
		const dialog = page.getByRole("dialog", { name: "Tambah titik penting" });
		await dialog.getByLabel("Nama", { exact: true }).fill(name);
		await choose(dialog, "Kategori", "Pendidikan");
		await dialog.getByRole("button", { name: "Pilih di peta" }).click();
		await expect(dialog).toBeHidden();
		await page.getByRole("region", { name: "Peta desa" }).click();
		await expect(dialog).toBeVisible();
		await expect(dialog.getByLabel("Nama", { exact: true })).toHaveValue(name);
		await expect(dialog.getByLabel("Lintang")).toHaveValue(/^-?\d+,\d+$/);
		await dialog.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(dialog).toBeHidden();

		const row = page.getByRole("row", { name: new RegExp(name) });
		await expect(row).toContainText("Pendidikan");
		await expect(row).toContainText("Aktif");
		await row.getByRole("button", { name: `Menu ${name}` }).click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(row).toContainText("Nonaktif");
	});

	test("the map screen has no axe violations", async ({ page }) => {
		const api = await arrange(page.request);
		await setBoundary(api);
		const name = `SDN 2 Cikadu ${tag()}`;
		await aLandmark(api, name);
		await page.goto(MAP);
		await expect(
			page.getByRole("heading", { name: "Peta desa", level: 2 }),
		).toBeVisible();
		await expect(
			page.getByRole("row", { name: new RegExp(name) }),
		).toBeVisible();
		await expect(page.locator(".leaflet-overlay-pane path")).toHaveCount(1);
		const result = await analyzeAxe(page);
		expect(result.violations).toEqual([]);
	});
});
