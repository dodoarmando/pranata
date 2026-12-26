import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import type { FamilyInput, FamilyRow } from "../src/api/generated/model";
import {
	getListRtFamiliesUrl,
	getRevealFamilyUrl,
} from "../src/api/generated/population/population";
import { analyzeAxe } from "./axe";
import {
	type Api,
	arrange,
	freeNumbers,
	sessionFile,
	theImportedRts,
} from "./helpers/arrange";

// Taking the Village over from a file (D-79). The tests share the RTs that the
// files name, so each one starts by emptying them.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

const IMPORT = "/admin/kependudukan/data-awal/impor";
const FIXTURES = resolve(
	import.meta.dirname,
	"../../api/tests/fixtures/import",
);
// Some of the names and numbers in the files.
const RESIDENTS =
	/nurhayati|sutrisno|suminah|yusuf|hasan|9999990101200|999999\d{10}/i;

const card = (serial: number) =>
	`999999010120${String(serial).padStart(4, "0")}`;

// `rts` are RT 1, 2 and 3 of RW 1 and RT 1 of RW 2.
async function start(page: Page) {
	const api = await arrange(page.request);
	const rts = await theImportedRts(api);
	// The Family of case A is also typed by hand in population.spec.ts.
	await freeNumbers(api, [card(1), "9999991203800001", "9999995507830002"]);
	await page.goto(IMPORT);
	return { api, rts };
}

async function choose(page: Page, file: string) {
	const chooser = page.waitForEvent("filechooser");
	await page.getByRole("button", { name: /^(Pilih|Ganti) berkas$/ }).click();
	await (await chooser).setFiles(resolve(FIXTURES, file));
}

async function counts(page: Page, ready: number, left: number, known = 0) {
	const count = (label: string) =>
		page.locator("dl > div").filter({ hasText: label }).locator("dd");
	await expect(count("Siap diambil")).toHaveText(`${ready} keluarga`);
	await expect(count("Perlu diketik")).toHaveText(`${left} keluarga`);
	await expect(count("Sudah tercatat")).toHaveText(`${known} keluarga`);
}

const reason = (page: Page, name: string) =>
	page.getByRole("region", { name: new RegExp(`^${name} `) });
const typeButton = (page: Page, name: string) =>
	page.getByRole("link", { name: `Ketik ${name}` });
const save = (page: Page) => page.getByRole("button", { name: "Simpan" });

async function keepsNothing(page: Page) {
	expect(page.url()).not.toMatch(RESIDENTS);
	expect(await page.title()).not.toMatch(RESIDENTS);
	expect(
		await page.evaluate(() =>
			JSON.stringify({ ...localStorage, ...sessionStorage }),
		),
	).not.toMatch(RESIDENTS);
}

const familiesOf = (api: Api, rtId: string) =>
	api.get<FamilyRow[]>(getListRtFamiliesUrl(rtId));

test("takes the Village over from Prodeskel's file and types the rest", async ({
	page,
}) => {
	const { api, rts } = await start(page);
	await expect(
		page.getByText(
			"Jangan buka lalu simpan ulang di Excel: digit terakhir NIK bisa hilang",
		),
	).toBeVisible();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await choose(page, "prodeskel.xls");
	await counts(page, 10, 5);
	await expect(page.getByText("15 keluarga, 34 orang")).toBeVisible();

	// The reason of each refused Family.
	await expect(reason(page, "Tidak ada Kepala Keluarga")).toContainText(
		"NURHAYATI",
	);
	await expect(reason(page, "Kepala Keluarga lebih dari satu")).toContainText(
		"BAMBANG",
	);
	await expect(reason(page, "Satu nomor KK di dua tempat")).toContainText(
		"TARNO",
	);
	await expect(reason(page, "Hubungan keluarga")).toContainText("MULYADI");
	const unknownRt = reason(page, "RT belum ada di Wilayah");
	await expect(
		unknownRt.getByRole("link", { name: "Buka Wilayah" }),
	).toBeVisible();
	await unknownRt.getByRole("button", { name: /^RT 009 RW 001 MAWAR/ }).click();
	await expect(unknownRt).toContainText("RUSLAN");
	// What is only worth a look says whom it is about once it is opened.
	await expect(page.getByText("SUMINAH")).toHaveCount(0);
	await page.getByRole("button", { name: /^NIK bukan 16 angka/ }).click();
	await expect(page.getByText("SUMINAH")).toBeVisible();
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// A word is matched, and the file is checked with it.
	const take = page.getByRole("button", { name: /^Ambil \d+ keluarga$/ });
	await page.getByLabel("Sepupu Jauh").selectOption({ label: "Famili Lain" });
	await expect(take).toBeDisabled();
	await page.getByRole("button", { name: "Periksa lagi" }).first().click();
	await counts(page, 11, 4);
	await expect(page.getByLabel("Sepupu Jauh")).toHaveValue("relative");

	// Nothing is recorded before the User has said so twice.
	await take.click();
	await expect(page.getByRole("dialog")).toContainText(
		"Ambil 11 keluarga dari berkas?",
	);
	await page.getByRole("button", { name: "Batal" }).click();
	expect(await familiesOf(api, rts[2] as string)).toEqual([]);
	await take.click();
	await page.getByRole("button", { name: "Ambil", exact: true }).click();
	await expect(page.getByText("11 keluarga sudah diambil dan")).toBeVisible();
	await counts(page, 0, 4, 11);
	expect(await familiesOf(api, rts[2] as string)).toHaveLength(2);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// Case G opens in the family form with what the file holds.
	await typeButton(page, "NURHAYATI").click();
	await expect(page.getByLabel("Nomor KK", { exact: true })).toHaveValue(
		card(7),
	);
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("NURHAYATI");
	await expect(page.getByLabel("Nama anggota 2")).toHaveValue("ILHAM");
	await expect(page.getByLabel("Tanggal lahir anggota 1")).toHaveValue(
		"19-09-1977",
	);
	await expect(page.getByLabel("Hubungan anggota 1")).toHaveValue("wife");
	await keepsNothing(page);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// Going back and forth loses nothing, and asks for nothing.
	await page.getByRole("link", { name: "Kembali ke hasil impor" }).click();
	await counts(page, 0, 4, 11);
	await expect(typeButton(page, "NURHAYATI")).toBeFocused();
	await typeButton(page, "NURHAYATI").click();
	await page.getByLabel("Hubungan anggota 1").selectOption("head");
	await save(page).click();
	await counts(page, 0, 3, 12);
	await expect(typeButton(page, "NURHAYATI")).toHaveCount(0);
	// The next one is at hand.
	await expect(typeButton(page, "BAMBANG")).toBeFocused();
	await keepsNothing(page);
	expect(await familiesOf(api, rts[1] as string)).toMatchObject([
		{ head_name: "HARTONO" },
		{ head_name: "NURHAYATI", members: 2 },
	]);

	// The same file again: nothing is left to take.
	await choose(page, "prodeskel.xls");
	await counts(page, 0, 3, 12);
	await expect(take).toHaveCount(0);

	// A reload forgets the file, and the form of its Family says so.
	await typeButton(page, "BAMBANG").click();
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("BAMBANG");
	await page.reload();
	await expect(
		page.getByText("tidak ada di hasil impor yang sedang terbuka"),
	).toBeVisible();
	await page.getByRole("link", { name: "Kembali ke hasil impor" }).click();
	await expect(
		page.getByRole("button", { name: "Pilih berkas" }),
	).toBeVisible();
});

test("a Family whose RT is not known is typed at the RT the User says", async ({
	page,
}) => {
	const { api, rts } = await start(page);
	await choose(page, "prodeskel.xls");
	await page.getByRole("button", { name: /RT 009 RW 001 MAWAR/ }).click();
	await page.getByRole("button", { name: "Ketik RUSLAN" }).click();
	const dialog = page.getByRole("dialog");
	await expect(dialog).toContainText("RT 009 RW 001 MAWAR");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await dialog.getByLabel("RT").selectOption(rts[2] as string);
	await dialog.getByRole("button", { name: "Ketik" }).click();
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("RUSLAN");
	await save(page).click();
	await counts(page, 10, 4, 1);
	expect(await familiesOf(api, rts[2] as string)).toMatchObject([
		{ head_name: "RUSLAN" },
	]);
});

test("a person on two cards is taken off one of them", async ({ page }) => {
	const { api, rts } = await start(page);
	await choose(page, "prodeskel-repeats.xls");
	await counts(page, 2, 7);
	const twice = reason(page, "Satu orang ada di dua kartu keluarga");
	await expect(twice).toContainText("Orangnya: YUSUF");

	// His own card first.
	await typeButton(page, "YUSUF").click();
	await expect(page.getByLabel("Nama anggota 2")).toHaveValue("LINDA");
	await save(page).click();
	// Then that of his parents, which says where he is by now.
	await expect(typeButton(page, "YUSUF")).toHaveCount(0);
	await typeButton(page, "HASAN").click();
	const recorded = page.getByText(
		"NIK: Sudah tercatat di keluarga YUSUF, RT 002 RW 001.",
	);
	await expect(recorded).toBeVisible();
	await save(page).click();
	await expect(page.getByRole("alert")).toContainText("Belum tersimpan");
	await expect(page.getByLabel("NIK anggota 3")).toBeFocused();
	await recorded.getByRole("button", { name: "Hapus baris ini" }).click();
	await expect(page.getByRole("dialog")).toContainText(
		"Orang ini tetap tercatat di keluarganya yang lain.",
	);
	await page.getByRole("button", { name: "Hapus", exact: true }).click();
	await expect(page.getByLabel("Nama anggota 3")).toHaveCount(0);
	await save(page).click();
	await expect(typeButton(page, "HASAN")).toHaveCount(0);
	await counts(page, 2, 5, 2);

	const [parents] = await familiesOf(api, rts[0] as string);
	const { members } = await api.post<FamilyInput>(
		getRevealFamilyUrl(parents?.id ?? ""),
	);
	expect(members.map(({ name }) => name)).toEqual(["HASAN", "ROHANI"]);
});

test("a file that cannot be read says why, and another can follow", async ({
	page,
}) => {
	await start(page);
	await choose(page, "prodeskel-numbers.xls");
	await expect(page.getByRole("alert")).toContainText(
		"digit terakhirnya sudah hilang",
	);
	await choose(page, "prodeskel-repeats.xls");
	await counts(page, 2, 7);
	await expect(page.getByRole("alert")).toHaveCount(0);
});

test("takes the Village over from OpenSID's file", async ({ page }) => {
	const { api, rts } = await start(page);
	await freeNumbers(api, [card(41), card(42)]);
	await choose(page, "opensid.xlsx");
	await counts(page, 2, 0);
	await expect(page.getByText("Di berkas OpenSID ini ada")).toContainText(
		"2 keluarga, 5 orang",
	);
	// Who has died is named, apart from the Families that are taken.
	await expect(
		page.getByRole("heading", { name: "Tidak diambil dari berkas" }),
	).toBeVisible();
	await page
		.getByRole("button", { name: /^Menurut berkas sudah tidak tinggal/ })
		.click();
	await expect(page.getByText("MBAH WIRYO")).toBeVisible();
	await keepsNothing(page);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	await page.getByRole("button", { name: "Ambil 2 keluarga" }).click();
	await page.getByRole("button", { name: "Ambil", exact: true }).click();
	await expect(page.getByText("2 keluarga sudah diambil dan")).toBeVisible();
	await counts(page, 0, 0, 2);
	await expect(page.getByText("MBAH WIRYO")).toHaveCount(1);
	expect(await familiesOf(api, rts[0] as string)).toMatchObject([
		{ head_name: "SUGENG", members: 3 },
	]);
	expect(await familiesOf(api, rts[3] as string)).toMatchObject([
		{ head_name: "ROSIDA", members: 2 },
	]);
});

// Loses the answer of the next take-over, which is recorded all the same.
async function takeWithoutAnswer(page: Page) {
	await page.route(
		"**/api/admin/population/import",
		async (route) => {
			await route.fetch();
			await route.abort();
		},
		{ times: 1 },
	);
	await page.getByRole("button", { name: "Ambil 10 keluarga" }).click();
	await page.getByRole("button", { name: "Ambil", exact: true }).click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
}

// What the screen says once 10 Families are taken over.
async function tellsWhatWasTaken(page: Page) {
	await expect(page.getByText("10 keluarga sudah diambil")).toHaveCount(1);
	await expect(page.getByText("sudah tercatat.")).toHaveCount(0);
	await expect(
		page.getByRole("heading", { name: "Sudah diambil, tetapi perlu dilihat" }),
	).toBeVisible();
	await page.getByRole("button", { name: /^NIK bukan 16 angka/ }).click();
	await expect(page.getByText("SUMINAH")).toBeVisible();
}

test("a double press takes the Families over once and says so", async ({
	page,
}) => {
	await start(page);
	await choose(page, "prodeskel.xls");
	let sent = 0;
	page.on("request", (request) => {
		if (request.url().endsWith("/population/import")) sent += 1;
	});
	await page.getByRole("button", { name: "Ambil 10 keluarga" }).click();
	await page.getByRole("button", { name: "Ambil", exact: true }).dblclick();
	await counts(page, 0, 5, 10);
	await tellsWhatWasTaken(page);
	expect(sent).toBe(1);
	// The words of those who were taken are settled.
	await expect(page.getByLabel("Pawang Hujan")).toHaveCount(0);
	await expect(page.getByLabel("Sepupu Jauh")).toBeVisible();
});

test("an answer that never came is told by the next take-over", async ({
	page,
}) => {
	const { api, rts } = await start(page);
	await choose(page, "prodeskel.xls");
	await takeWithoutAnswer(page);
	await page.getByRole("button", { name: "Ambil 10 keluarga" }).click();
	await page.getByRole("button", { name: "Ambil", exact: true }).click();
	await counts(page, 0, 5, 10);
	await tellsWhatWasTaken(page);
	expect(await familiesOf(api, rts[2] as string)).toHaveLength(2);
});

test("an answer that never came is told by the next check, without typed Families", async ({
	page,
}) => {
	await start(page);
	await choose(page, "prodeskel.xls");
	await takeWithoutAnswer(page);
	await typeButton(page, "NURHAYATI").click();
	await page.getByLabel("Hubungan anggota 1").selectOption("head");
	await save(page).click();
	await counts(page, 10, 4, 1);
	await page.getByRole("button", { name: "Periksa lagi" }).first().click();
	await counts(page, 0, 4, 11);
	await tellsWhatWasTaken(page);

	// Back in the form of the Family that was typed.
	await page.goBack();
	await expect(page.getByText("Keluarga ini sudah tersimpan.")).toBeVisible();
});

test("a Family that needs no typing is put aside and taken back", async ({
	page,
}) => {
	await start(page);
	await choose(page, "prodeskel-repeats.xls");
	await counts(page, 2, 7);
	// The line of totals.
	await page
		.getByRole("button", { name: "Lewati Tanpa nama kepala keluarga" })
		.click();
	await counts(page, 2, 6);
	await expect(page.getByText("1 keluarga dilewati")).toBeVisible();
	await page.getByRole("button", { name: "Lewati HASAN" }).click();
	await expect(typeButton(page, "YUSUF")).toBeFocused();
	await page.getByRole("button", { name: /^Dilewati/ }).click();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await page.getByRole("button", { name: "Kembalikan HASAN" }).click();
	await expect(typeButton(page, "HASAN")).toBeFocused();
	await counts(page, 2, 6);
});
