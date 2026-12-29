import { randomUUID } from "node:crypto";
import { expect, test } from "@playwright/test";
import { visibleNav } from "../src/admin/nav";
import type {
	PopulationStatus,
	StayDetail,
	StayInput,
	StayNumber,
	StayPage,
} from "../src/api/generated/model";
import {
	getCreateStayUrl,
	getEndStayUrl,
	getGetPopulationStatusUrl,
	getGetStayUrl,
	getListStaysUrl,
	getRevealStayUrl,
	getUpdateStayUrl,
	getVoidStayUrl,
} from "../src/api/generated/population/population";
import { analyzeAxe } from "./axe";
import { type Api, arrange, sessionFile, tag } from "./helpers/arrange";
import { onlyReading, passes, refuse } from "./helpers/pages";

// The Temporary Stays (D-83), after population-locked.spec.ts has locked the
// Baseline for good. It makes stays of its own, so it can run again.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

test.beforeEach(async ({ page }) => {
	const api = await arrange(page.request);
	const status = await api.get<PopulationStatus>(getGetPopulationStatusUrl());
	expect(status.locked, "population-locked ran before").toBe(true);
});

const STAYS = "/admin/kependudukan/sementara";
const PASSPORT = "M99123456";

/** A foreigner who came long ago and has not left. */
const aStay = (api: Api, change: Partial<StayInput> = {}) =>
	api.post<StayDetail>(getCreateStayUrl(), {
		id: randomUUID(),
		updated_at: null,
		name: `Kim Minji ${tag()}`,
		sex: "female",
		identity_number: PASSPORT,
		birth_place: "Busan",
		birth_date: "1991-02-01",
		age: null,
		occupation: null,
		nationality: "wna",
		country_of_origin: "Korea Selatan",
		from: "Kota Sorek",
		purpose: null,
		host_name: "Karto",
		host_address: null,
		arrived_on: "2025-02-03",
		left_on: null,
		notes: null,
		...change,
	});

const readStay = (api: Api, id: string) =>
	api.get<StayDetail>(getGetStayUrl(id));
const numberOf = async (api: Api, id: string) =>
	(await api.post<StayNumber>(getRevealStayUrl(id))).identity_number;

test("a stay is recorded, corrected and found again", async ({ page }) => {
	const api = await arrange(page.request);
	const name = `Kim Minji ${tag()}`;
	await page.goto(STAYS);
	await page.getByRole("link", { name: "Catat kedatangan" }).click();
	const save = page.getByRole("button", { name: "Simpan" });
	await save.click();
	await expect(page.getByLabel("Nama lengkap")).toBeFocused();
	await expect(page.getByText("Belum tersimpan. Perbaiki dulu")).toBeVisible();
	await passes(page, "the form of a stay with what is missing");

	await page.getByLabel("Nama lengkap").fill(name);
	await page.getByLabel("Jenis kelamin").selectOption({ label: "Perempuan" });
	await page.getByLabel("Nomor identitas").fill("m 9912 3456");
	await page.getByLabel("Umur (tahun)").fill("34");
	await page.getByLabel("Kewarganegaraan").selectOption("wna");
	await page.getByLabel("Tanggal datang").fill("3/2/2025");
	await page.getByLabel("Nama pemilik rumah").fill("Karto");
	await save.click();
	await expect(page.getByLabel("Negara asal")).toBeFocused();
	await page.getByLabel("Negara asal").fill("Korea Selatan");
	await save.click();

	await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
	await expect(page).toHaveTitle(/^Data penduduk sementara/);
	await expect(page.getByText("WNA, Korea Selatan")).toBeVisible();
	await expect(page.getByText("Masih di sini")).toBeVisible();
	await expect(page.getByText(PASSPORT)).toHaveCount(0);
	await page.getByRole("button", { name: "Tampilkan nomor" }).click();
	await expect(page.getByText(PASSPORT)).toBeVisible();
	await passes(page, "one stay");
	const id = page.url().split("/").at(-1) ?? "";

	// A correction of something else leaves the number as it was.
	await page.getByRole("link", { name: "Ubah" }).click();
	await expect(page.getByLabel("Nomor identitas")).toHaveValue(PASSPORT);
	await expect(page.getByLabel("Tanggal datang")).toHaveValue("03-02-2025");
	await page.getByLabel("Pekerjaan").fill("Perawat");
	await save.click();
	await expect(page.getByText("Perawat")).toBeVisible();
	expect(await numberOf(api, id)).toBe(PASSPORT);

	// By name, in the body of the search alone.
	await page.goto(STAYS);
	const asked = page.waitForRequest(
		(sent) =>
			sent.url().endsWith(getListStaysUrl()) &&
			sent.postDataJSON().filter.text === name,
	);
	await page.getByRole("searchbox", { name: "Cari nama" }).fill(name);
	await asked;
	await expect(page.getByRole("link", { name })).toBeVisible();
	await page.getByRole("button", { name: "Saring" }).click();
	await page.getByRole("checkbox", { name: "Masih di sini" }).check();
	await page.getByLabel("Tahun datang").selectOption("2025");
	await expect(page.getByRole("link", { name })).toBeVisible();
	await passes(page, "the list of stays");
	await page.getByLabel("Tahun datang").selectOption("2024");
	await expect(page.getByText("Tidak ada yang cocok.")).toBeVisible();
	await page.getByRole("searchbox").fill("9900000000000001");
	await expect(page.getByText("Dicari menurut nama saja")).toBeVisible();
	expect(page.url()).toMatch(/sementara$/);
});

test("a form that cannot read the whole number does not come up", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const { id } = await aStay(api);
	await page.route(`**${getRevealStayUrl(id)}`, (route) =>
		refuse(route, 403, "forbidden"),
	);
	await page.goto(`${STAYS}/${id}/ubah`);
	await expect(page.getByRole("alert")).toBeVisible();
	await expect(page.getByRole("button", { name: "Simpan" })).toHaveCount(0);
	await page.unroute(`**${getRevealStayUrl(id)}`);
	expect(await numberOf(api, id)).toBe(PASSPORT);
});

test("a save whose answer was lost makes one stay, also when it is changed", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const name = `Kim Minji ${tag()}`;
	await page.goto(`${STAYS}/baru`);
	await page.getByLabel("Nama lengkap").fill(name);
	await page.getByLabel("Jenis kelamin").selectOption("female");
	await page.getByLabel("Umur (tahun)").fill("34");
	await page.getByLabel("Tanggal datang").fill("03-02-2025");
	await page.getByLabel("Nama pemilik rumah").fill("Karto");
	await page.route(
		`**${getCreateStayUrl()}`,
		async (route) => {
			await route.fetch();
			await route.abort();
		},
		{ times: 1 },
	);
	const save = page.getByRole("button", { name: "Simpan" });
	await save.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus.");
	await page.getByLabel("Datang dari").fill("Kota Sorek");
	await save.click();
	await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
	await expect(page.getByText("Kota Sorek")).toBeVisible();
	// The search finds names that are like it, too.
	const { stays } = await api.post<StayPage>(getListStaysUrl(), {
		filter: { text: name },
	});
	expect(stays.filter((stay) => stay.name === name)).toHaveLength(1);
});

test("a correction that a colleague overtook asks what to do", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const stay = await aStay(api);
	await page.goto(`${STAYS}/${stay.id}/ubah`);
	await page.getByLabel("Pekerjaan").fill("Perawat");
	const { identity_number_masked: _, voided: __, ...fields } = stay;
	await api.put(getUpdateStayUrl(stay.id), {
		...fields,
		identity_number: PASSPORT,
		purpose: "Berkunjung",
	});
	await page.getByRole("button", { name: "Simpan" }).click();
	const ask = page.getByRole("dialog", {
		name: "Data sudah diubah orang lain",
	});
	await ask.getByRole("button", { name: "Muat versi terbaru" }).click();
	await expect(page.getByLabel("Maksud kedatangan")).toHaveValue("Berkunjung");
	await expect(page.getByLabel("Pekerjaan")).toHaveValue("");
	await expect(page.getByLabel("Nomor identitas")).toHaveValue(PASSPORT);
});

test("a stay is ended, also when the answer was lost", async ({ page }) => {
	const api = await arrange(page.request);
	const { id } = await aStay(api);
	await page.goto(`${STAYS}/${id}`);
	await page.getByRole("button", { name: "Catat kepergian" }).click();
	const ask = page.getByRole("dialog", { name: "Catat kepergian?" });
	const day = ask.getByLabel("Tanggal pergi");
	const press = ask.getByRole("button", { name: "Simpan" });
	await day.fill("02-02-2025");
	await press.click();
	await expect(ask).toContainText("tidak boleh sebelum tanggal datang");
	await expect(day).toBeFocused();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await day.fill("4-3-2025");
	await page.route(
		`**${getEndStayUrl(id)}`,
		async (route) => {
			await route.fetch();
			await route.abort();
		},
		{ times: 1 },
	);
	await press.click();
	await expect(ask.getByRole("alert")).toContainText("Koneksi terputus.");
	await press.click();
	await expect(ask).toHaveCount(0);
	await expect(page.getByText("04-03-2025")).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Catat kepergian" }),
	).toHaveCount(0);
	expect((await readStay(api, id)).left_on).toBe("2025-03-04");
});

test("a stay is voided with a reason and stays visible", async ({ page }) => {
	const api = await arrange(page.request);
	const { id, name } = await aStay(api);
	await page.goto(`${STAYS}/${id}`);
	await page.getByRole("button", { name: "Batalkan catatan" }).click();
	const ask = page.getByRole("dialog", { name: "Batalkan catatan ini?" });
	const press = ask.getByRole("button", { name: "Batalkan catatan" });
	await press.click();
	await expect(ask.getByLabel("Alasan")).toBeFocused();
	await ask.getByLabel("Alasan").fill("Nomor 9900000000000001");
	await press.click();
	await expect(ask).toContainText("Jangan tulis NIK atau nomor KK di sini.");
	await ask.getByLabel("Alasan").fill("Tercatat dua kali");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await press.click();
	await expect(ask).toHaveCount(0);
	const heading = page.getByRole("heading", { level: 1 });
	await expect(heading).toContainText("Dibatalkan");
	await expect(page.getByText("Tercatat dua kali")).toBeVisible();
	await expect(page.getByRole("link", { name: "Ubah" })).toHaveCount(0);
	await passes(page, "a voided stay");
	await page.goto(STAYS);
	await page.getByRole("searchbox").fill(name);
	await expect(page.getByRole("row").filter({ hasText: name })).toContainText(
		"Dibatalkan",
	);
	// Somebody else may have done it first.
	const other = await aStay(api);
	await page.goto(`${STAYS}/${other.id}`);
	await page.getByRole("button", { name: "Batalkan catatan" }).click();
	await ask.getByLabel("Alasan").fill("Salah orang");
	await api.post(getVoidStayUrl(other.id), { reason: "Tercatat dua kali" });
	await press.click();
	await expect(ask.getByRole("alert")).toContainText("sudah dibatalkan");
});

test("a User who may only read sees a stay without its number or buttons", async ({
	page,
}) => {
	const { id, name } = await aStay(await arrange(page.request));
	await onlyReading(page);
	await page.goto(STAYS);
	await expect(page.getByRole("searchbox")).toBeVisible();
	await expect(
		page.getByRole("link", { name: "Catat kedatangan" }),
	).toHaveCount(0);
	await page.goto(`${STAYS}/${id}`);
	await expect(page.getByRole("heading", { level: 1, name })).toBeVisible();
	await expect(
		page.getByRole("button", { name: /Tampilkan nomor|Catat|Batalkan/ }),
	).toHaveCount(0);
	await expect(page.getByRole("link", { name: "Ubah" })).toHaveCount(0);
});

// admin-menu.spec.ts opens the menu as it is before the lock.
test("every item of Kependudukan opens once the data is locked", async ({
	page,
}) => {
	const [group] = visibleNav(["resident.read"], "demo", true);
	const items = group?.items ?? [];
	expect(items.map(({ label }) => label)).toEqual([
		"Penduduk",
		"Keluarga",
		"Peristiwa",
		"Penduduk sementara",
		"Rekap bulanan",
		"Cetak buku dan daftar",
	]);
	await page.goto(STAYS);
	const menu = page.getByRole("navigation", { name: "Menu admin" });
	for (const { label, to } of items) {
		await menu.getByRole("link", { name: label, exact: true }).click();
		await expect(
			page.getByRole("heading", { level: 1, name: label }),
		).toBeVisible();
		await expect(page).toHaveURL(new RegExp(`${to}$`));
		await expect(page.getByRole("alert")).toHaveCount(0);
		await passes(page, label);
	}
});
