import { expect as base, type Page, test } from "@playwright/test";
import type { FamilyInput, FamilyRow } from "../src/api/generated/model";
import {
	getListRtFamiliesUrl,
	getRevealFamilyUrl,
	getUpdateFamilyUrl,
} from "../src/api/generated/population/population";
import { analyzeAxe } from "./axe";
import {
	type Api,
	aFamily,
	aNumber,
	anRt,
	arrange,
	freeNumbers,
	sessionFile,
	tag,
} from "./helpers/arrange";

declare global {
	interface Window {
		// The addresses a page made for its PDFs, and whether they still work.
		blobs: { url: string; type: string; open: boolean }[];
	}
}

// Data awal and the family form (D-76, D-77). Each test has an RT of its own.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

const FAMILIES = "**/api/admin/population/families";
const SAVE_NEXT = "Simpan, lanjut KK berikutnya";

// A family card as the fingers type it, row by row of its two tables. A field
// the NIK has filled in, or that is right already, is "": only the key to the
// next one. A list is chosen by its first letters.
const CARD = {
	number: "9999990101200001",
	first: [
		[
			"Sutrisno",
			"9999991203800001",
			"",
			"Wonogiri",
			"",
			"isl",
			"tamat sd",
			"peta",
		],
		["Wagiyem", "9999995507830002", "", "Klaten", "", "isl", "sltp", "mengur"],
		["Budi Utomo", "9999990201090003", "", "Sorek", "", "isl", "sltp", "pel"],
		["Rini Lestari", "", "p", "Sorek", "05062015", "isl", "belum", "belum"],
	],
	second: [
		["kawin", "", "", "Karto", "Ngatmi"],
		["kawin", "istri", "", "Paimin", "Sumiyati"],
		["belum", "anak", "", "Sutrisno", "Wagiyem"],
		["belum", "anak", "", "Sutrisno", "Wagiyem"],
	],
};

const expect = base.extend({
	toContainResidentData(received: unknown) {
		const text = JSON.stringify(received).toLowerCase();
		const secrets = [
			CARD.number,
			...CARD.first.flatMap(([name = "", nik = ""]) => [name, nik]),
			...CARD.second.flatMap((row) => row.slice(3)),
		].filter(Boolean);
		const found = secrets.filter((one) => text.includes(one.toLowerCase()));
		return {
			pass: found.length > 0,
			message: () => `found ${found.join(", ") || "nothing"} in ${text}`,
		};
	},
});

const newFamily = (rtId: string) =>
	`/admin/kependudukan/data-awal/rt/${rtId}/baru`;
const editFamily = (id: string) => `/admin/kependudukan/keluarga/${id}/ubah`;

const familiesOf = (api: Api, rtId: string) =>
	api.get<FamilyRow[]>(getListRtFamiliesUrl(rtId));
const stored = (api: Api, id: string) =>
	api.post<FamilyInput>(getRevealFamilyUrl(id));

// A Family of one, which is the least that can be saved.
async function typeHead(page: Page, name: string) {
	await page.getByLabel("Nama anggota 1").fill(name);
	await page.getByLabel("L/P anggota 1").selectOption("male");
}

async function sideways(page: Page): Promise<number> {
	return page.evaluate(
		() =>
			document.documentElement.scrollWidth -
			document.documentElement.clientWidth,
	);
}

test("types a Family of four with the keyboard, one key between two fields", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await freeNumbers(api, [
		CARD.number,
		...CARD.first.flatMap(([, nik]) => (nik ? [nik] : [])),
	]);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await expect(page.getByLabel("Nomor KK")).toBeFocused();
	const type = async (text: string) => {
		if (text) await page.keyboard.type(text);
		await page.keyboard.press("Tab");
	};
	for (const field of [CARD.number, "Jl. Melati 7", "4"]) await type(field);
	for (const row of CARD.first) for (const field of row) await type(field);
	for (const row of CARD.second) for (const field of row) await type(field);
	await expect(page.getByRole("button", { name: SAVE_NEXT })).toBeFocused();
	expect(await page.title()).not.toContainResidentData();
	await page.keyboard.press("Enter");
	await expect(page.getByText("1 KK terisi")).toBeVisible();
	await expect(page.getByLabel("Nomor KK")).toBeFocused();
	await expect(page.getByLabel("Nomor KK")).toHaveValue("");
	expect(
		await page.evaluate(() => ({ ...localStorage, ...sessionStorage })),
	).not.toContainResidentData();
	expect(page.url()).not.toContainResidentData();

	// What was typed is what is recorded.
	const [saved] = await familiesOf(api, rt.id);
	const { members, ...card } = await stored(api, saved?.id ?? "");
	expect(card).toMatchObject({
		card_number: CARD.number,
		address: "Jl. Melati 7",
	});
	expect(members).toHaveLength(4);
	expect(members[0]).toMatchObject({
		name: "Sutrisno",
		nik: "9999991203800001",
		sex: "male",
		birth_place: "Wonogiri",
		birth_date: "1980-03-12",
		religion: "islam",
		education: "primary",
		occupation: 9,
		marital_status: "married",
		relationship: "head",
		citizenship: "wni",
		father_name: "Karto",
		mother_name: "Ngatmi",
	});
	expect(members[1]).toMatchObject({
		sex: "female",
		birth_date: "1983-07-15",
		education: "junior",
		occupation: 2,
		relationship: "wife",
	});
	expect(members[3]).toMatchObject({
		nik: null,
		sex: "female",
		birth_date: "2015-06-05",
		education: "primary_unfinished",
		occupation: 1,
		marital_status: "single",
		relationship: "child",
	});
});

test("Enter goes on to the next field and saves nothing", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await expect(page.getByLabel("Nomor KK")).toBeFocused();
	await page.keyboard.press("Enter");
	await expect(page.getByLabel("Alamat (jalan atau rumah)")).toBeFocused();
	await page.keyboard.press("Enter");
	await page.keyboard.type("2");
	await page.keyboard.press("Enter");
	await expect(page.getByLabel("Nama anggota 1")).toBeFocused();
	await page.keyboard.type("Sutrisno");
	await page.keyboard.press("Enter");
	await expect(page.getByLabel("NIK anggota 1")).toBeFocused();
	await expect(page.getByLabel("Nama anggota 2")).toBeVisible();
	await expect(page.getByRole("alert")).toHaveCount(0);
	expect(await familiesOf(api, rt.id)).toEqual([]);
});

test("a number that is recorded already names its Family", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const [card_number, nik] = [aNumber(), aNumber("120380")];
	await aFamily(
		api,
		rt.id,
		[{ name: "Sutrisno", sex: "male", relationship: "head", nik }],
		{ card_number },
	);
	await page.goto(newFamily(rt.id));
	const where = `Sudah tercatat di keluarga Sutrisno, ${rt.label}`;
	await page.getByLabel("Nomor KK").fill(card_number);
	await page.keyboard.press("Tab");
	await expect(page.getByText(where)).toBeVisible();
	await page.getByLabel("NIK anggota 1").fill(nik);
	await page.keyboard.press("Tab");
	await expect(page.getByText(where)).toHaveCount(2);
	// The NIK also said when they were born, as staff write it.
	await expect(page.getByLabel("Tanggal lahir anggota 1")).toHaveValue(
		"12-03-1980",
	);
	await expect(page.getByLabel("L/P anggota 1")).toHaveValue("male");

	// Another date is a warning, not a refusal.
	await page.getByLabel("Tanggal lahir anggota 1").fill("13031980");
	await page.keyboard.press("Tab");
	await expect(page.getByText("Tidak cocok dengan NIK")).toBeVisible();
	expect((await analyzeAxe(page)).violations).toEqual([]);
});

test("the same name and birth date elsewhere warns and still saves", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = `Sutrisno ${tag()}`;
	await aFamily(api, rt.id, [
		{ name, sex: "male", relationship: "head", birth_date: "1980-03-12" },
	]);
	await page.goto(newFamily(rt.id));
	await typeHead(page, name.toUpperCase());
	await page.getByLabel("Tanggal lahir anggota 1").fill("12-03-1980");
	await page.keyboard.press("Tab");
	await expect(
		page.getByText(
			`Nama dan tanggal lahir yang sama sudah tercatat di keluarga ${name}, ${rt.label}`,
		),
	).toBeVisible();
	await page.getByRole("button", { name: SAVE_NEXT }).click();
	await expect(page.getByText("2 KK terisi")).toBeVisible();
});

test("a form that cannot be saved names the field and goes there", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await page.getByLabel("Jumlah anggota").fill("2");
	await typeHead(page, "Sutrisno");
	await page.getByLabel("Nama anggota 2").fill("Wagiyem");
	const save = page.getByRole("button", { name: SAVE_NEXT });
	await save.click();
	await expect(page.getByLabel("L/P anggota 2")).toBeFocused();
	await expect(page.getByText("L/P: Isian ini wajib diisi.")).toBeVisible();
	await expect(
		page.getByText("Hubungan: Isian ini wajib diisi."),
	).toBeVisible();
	await page.getByLabel("L/P anggota 2").selectOption("female");
	await page.getByLabel("Hubungan anggota 2").selectOption("head");
	await save.click();
	// What only the API checks.
	await expect(
		page.getByText("Keluarga hanya boleh punya satu Kepala Keluarga."),
	).toBeVisible();
	await page.getByLabel("Hubungan anggota 2").selectOption("wife");
	await page.getByText("Dapat membaca dan keterangan").click();
	await page
		.getByLabel("Keterangan anggota 2")
		.fill("NIK lama 9999 9955 0783 0002");
	await page.getByText("Dapat membaca dan keterangan").click();
	await save.click();
	// Its section opens again to show it.
	await expect(page.getByLabel("Keterangan anggota 2")).toBeFocused();
	await expect(page.getByText("Jangan tulis NIK atau nomor KK")).toBeVisible();
	expect(await familiesOf(api, rt.id)).toEqual([]);
});

test("a half-typed form asks before it is left", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	const away = page.getByRole("link", { name: "Lihat daftar keluarga" });
	await away.click();
	const ask = page.getByRole("dialog", { name: "Perubahan belum disimpan" });
	await expect(ask).toBeVisible();
	await ask.getByRole("button", { name: "Tetap di sini" }).click();
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("Sutrisno");
	await away.click();
	await ask.getByRole("button", { name: "Tinggalkan" }).click();
	await expect(page.getByText("Belum ada keluarga di RT ini.")).toBeVisible();
});

test("a save while offline keeps every field and works once online", async ({
	page,
	context,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await page.getByLabel("Alamat (jalan atau rumah)").fill("Jl. Melati 7");
	await typeHead(page, "Sutrisno");
	await context.setOffline(true);
	const save = page.getByRole("button", { name: SAVE_NEXT });
	await save.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	await expect(page.getByLabel("Alamat (jalan atau rumah)")).toHaveValue(
		"Jl. Melati 7",
	);
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("Sutrisno");
	await context.setOffline(false);
	await save.click();
	await expect(page.getByText("1 KK terisi")).toBeVisible();
	expect(await familiesOf(api, rt.id)).toHaveLength(1);
});

test("a save whose answer is lost, then a corrected name, is one Family", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await typeHead(page, "Sutrisna");
	// It reaches the API, and the line drops before the answer is back.
	await page.route(
		FAMILIES,
		async (route) => {
			await route.fetch();
			await route.abort("connectionreset");
		},
		{ times: 1 },
	);
	const save = page.getByRole("button", { name: SAVE_NEXT });
	await save.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	const [first] = await familiesOf(api, rt.id);
	const before = await stored(api, first?.id ?? "");

	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	await save.click();
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("");
	await expect(page.getByRole("dialog")).toHaveCount(0);
	const families = await familiesOf(api, rt.id);
	expect(families.map((family) => family.head_name)).toEqual(["Sutrisno"]);
	// The same person, corrected: not one deleted and another recorded.
	const after = await stored(api, families[0]?.id ?? "");
	expect(after.members[0]?.id).toBe(before.members[0]?.id);
});

test("a correction whose answer is lost counts as saved the next time", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisna", sex: "male", relationship: "head" },
	]);
	await page.goto(editFamily(family.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	await page.route(
		`**${getUpdateFamilyUrl(family.id)}`,
		async (route) => {
			await route.fetch();
			await route.abort("connectionreset");
		},
		{ times: 1 },
	);
	const save = page.getByRole("button", { name: "Simpan", exact: true });
	await save.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	await save.click();
	await expect(page.getByRole("link", { name: "Sutrisno" })).toBeVisible();
	await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("a Family somebody else changed asks whose version stays", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisna", sex: "male", relationship: "head" },
	]);
	await page.goto(editFamily(family.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	const theirs = await stored(api, family.id);
	await api.put(getUpdateFamilyUrl(family.id), {
		...theirs,
		address: "Jl. Kenanga 1",
	});
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	const ask = page.getByRole("dialog", {
		name: "Data sudah diubah orang lain",
	});
	await ask.getByRole("button", { name: "Muat versi terbaru" }).click();
	await expect(page.getByLabel("Alamat (jalan atau rumah)")).toHaveValue(
		"Jl. Kenanga 1",
	);
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("Sutrisna");

	// The other answer: what this User typed replaces it.
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	await api.put(getUpdateFamilyUrl(family.id), {
		...(await stored(api, family.id)),
		address: "Jl. Kenanga 2",
	});
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await ask.getByRole("button", { name: "Simpan perubahan saya" }).click();
	await expect(page.getByRole("link", { name: "Sutrisno" })).toBeVisible();
	expect(await stored(api, family.id)).toMatchObject({
		address: "Jl. Kenanga 1",
		members: [{ id: theirs.members[0]?.id, name: "Sutrisno" }],
	});
});

test("opening a Family's form reveals its numbers once, and no address or title names it", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = `Sutrisno ${tag()}`;
	const nik = aNumber("120380");
	const family = await aFamily(api, rt.id, [
		{ name, sex: "male", relationship: "head", nik },
		{ name: "Budi", sex: "male", relationship: "child" },
	]);
	let reveals = 0;
	page.on("request", (request) => {
		if (request.url().endsWith("/reveal")) reveals += 1;
	});
	await page.goto(`/admin/kependudukan/data-awal/rt/${rt.id}`);
	await page.getByRole("link", { name }).click();
	await expect(page.getByLabel("NIK anggota 1")).toHaveValue(nik);
	await expect(page).toHaveTitle(/^Ubah keluarga/);
	expect(page.url()).toContain(family.id);
	// Coming back to the tab is no second look.
	await page.evaluate(() =>
		document.dispatchEvent(new Event("visibilitychange")),
	);
	await expect(page.getByLabel("Nomor KK")).toBeFocused();

	await page.getByRole("button", { name: "Hapus Budi" }).click();
	const ask = page.getByRole("dialog", { name: "Hapus Budi?" });
	await ask.getByRole("button", { name: "Hapus", exact: true }).click();
	await expect(page.getByLabel("Nama anggota 2")).toHaveCount(0);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await expect(page.getByRole("link", { name })).toBeVisible();
	expect(reveals).toBe(1);
	expect((await stored(api, family.id)).members).toHaveLength(1);
});

test("an RT is printed, ticked, and marked once a Family changes", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await aFamily(api, rt.id, [
		{ name: "Sutrisno", sex: "male", relationship: "head" },
	]);
	// The page's CSP keeps a test from reading the PDF at its address.
	await page.addInitScript(() => {
		window.blobs = [];
		const { createObjectURL, revokeObjectURL } = URL;
		URL.createObjectURL = (blob: Blob) => {
			const url = createObjectURL(blob);
			window.blobs.push({ url, type: blob.type, open: true });
			return url;
		};
		URL.revokeObjectURL = (url) => {
			revokeObjectURL(url);
			for (const blob of window.blobs) if (blob.url === url) blob.open = false;
		};
	});
	await page.goto("/admin/kependudukan/data-awal");
	await expect(page.getByText("Data contoh")).toBeVisible();
	await page.getByRole("link", { name: rt.label }).click();
	await expect(
		page.getByRole("heading", { level: 1, name: rt.label }),
	).toBeVisible();

	await page.getByRole("button", { name: "Cetak daftar periksa" }).click();
	const print = page.getByRole("dialog", { name: "Cetak daftar periksa" });
	await print.getByLabel("Kertas").selectOption("a4");
	await print.getByRole("button", { name: "Siapkan PDF" }).click();
	const link = print.getByRole("link", { name: "Buka PDF" });
	await expect(link).toHaveAttribute("href", /^blob:/);
	await expect(link).toHaveAttribute("target", "_blank");
	const url = await link.getAttribute("href");
	const blobs = () => page.evaluate(() => window.blobs);
	expect(await blobs()).toEqual([{ url, type: "application/pdf", open: true }]);
	await print.getByRole("button", { name: "Tutup" }).first().click();
	expect(await blobs()).toEqual([
		{ url, type: "application/pdf", open: false },
	]);

	const tick = page.getByRole("checkbox", { name: "Sudah diperiksa ketua RT" });
	await tick.click();
	await expect(tick).toBeChecked();
	const changed = page.getByText("Berubah sejak diperiksa", { exact: true });
	await expect(changed).toHaveCount(0);
	await aFamily(api, rt.id, [
		{ name: "Harto", sex: "male", relationship: "head" },
	]);
	await page.reload();
	await expect(
		page.getByRole("row").filter({ hasText: "Harto" }).filter({ has: changed }),
	).toBeVisible();
	await expect(changed).toHaveCount(1);
	await page.getByRole("button", { name: "Tandai diperiksa lagi" }).click();
	await expect(changed).toHaveCount(0);
	await expect(tick).toBeChecked();
});

test("without an RT, Data awal leads to Wilayah", async ({ page }) => {
	await page.route("**/api/admin/population/progress", (route) =>
		route.fulfill({ json: { rts: [], families: 0, residents: 0 } }),
	);
	await page.goto("/admin/kependudukan/data-awal");
	await expect(
		page.getByText("Isi RW dan RT di menu Wilayah dulu"),
	).toBeVisible();
	await page.getByRole("link", { name: "Buka Wilayah" }).click();
	await expect(page).toHaveURL(/\/admin\/desa\/wilayah$/);
});

test("the home screen shows the RTs that are not checked yet", async ({
	page,
}) => {
	await anRt(await arrange(page.request));
	await page.goto("/admin");
	const card = page.getByRole("region", { name: "Data awal penduduk" });
	await card
		.getByRole("link", { name: /^RT \d{3}/ })
		.first()
		.click();
	await expect(page).toHaveURL(/\/admin\/kependudukan\/data-awal\/rt\//);
});

for (const width of [1280, 390]) {
	test(`the RT's page and the form pass axe and fit ${width} px`, async ({
		page,
	}) => {
		await page.setViewportSize({ width, height: 800 });
		const api = await arrange(page.request);
		const rt = await anRt(api);
		const family = await aFamily(
			api,
			rt.id,
			[
				{
					name: "Sutrisno Adiwijaya Kusumaningrat",
					sex: "male",
					relationship: "head",
					nik: aNumber("120380"),
				},
				{ name: "Wagiyem", sex: "female", relationship: "wife" },
			],
			{ card_number: aNumber(), address: "Jl. Melati 7" },
		);
		for (const path of [
			`/admin/kependudukan/data-awal/rt/${rt.id}`,
			newFamily(rt.id),
			editFamily(family.id),
		]) {
			await page.goto(path);
			await expect(page.locator('[data-slot="skeleton"]')).toHaveCount(0);
			await expect(
				page.getByLabel("Nomor KK").or(page.getByText("Sudah diperiksa")),
			).toBeVisible();
			if (path.endsWith("ubah")) {
				await page.getByText("Dapat membaca dan keterangan").click();
			}
			expect((await analyzeAxe(page)).violations, path).toEqual([]);
			expect(await sideways(page), path).toBeLessThanOrEqual(0);
		}
	});
}
