import { expect as base, type Page, test } from "@playwright/test";
import type {
	Dashboard,
	FamilyInput,
	FamilyRow,
} from "../src/api/generated/model";
import {
	getListRtFamiliesUrl,
	getRevealFamilyUrl,
	getTransferResidentUrl,
	getUpdateFamilyUrl,
} from "../src/api/generated/population/population";
import { getDeactivateRegionUnitUrl } from "../src/api/generated/region/region";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	type Api,
	aFamily,
	aLinkedUser,
	aNumber,
	anRt,
	arrange,
	freeNumbers,
	redeem,
	sessionFile,
	tag,
} from "./helpers/arrange";
import { holdScreens } from "./helpers/pages";
import { ORIGIN } from "./stack";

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

test("a press on the save button counts though the last field moves the bar", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	await page.getByLabel("L/P anggota 1").selectOption("male");
	// Leaving the field puts a line under its row.
	await page.getByLabel("Tanggal lahir anggota 1").fill("31021981");
	await page.getByRole("button", { name: SAVE_NEXT }).click();
	await expect(page.getByRole("alert")).toContainText("Belum tersimpan");
	await expect(page.getByLabel("Tanggal lahir anggota 1")).toBeFocused();
	await page.getByLabel("Tanggal lahir anggota 1").fill("");
	await page.getByLabel("L/P anggota 1").selectOption("");
	// And what the NIK says is filled in before the save looks for it.
	await page.getByLabel("NIK anggota 1").fill(aNumber("120380"));
	await page.getByRole("button", { name: SAVE_NEXT }).click();
	await expect(page.getByText("1 KK terisi")).toBeVisible();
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
	const family = (await familiesOf(api, rt.id))[0];
	await page.getByLabel("Nomor KK").fill(card_number);
	await page.keyboard.press("Tab");
	await expect(page.getByText(where)).toBeVisible();
	await page.getByLabel("NIK anggota 1").fill(nik);
	await page.keyboard.press("Tab");
	await expect(page.getByText(where)).toHaveCount(2);
	// The link to it is no stop on the way to the next field, or the next row
	// would be typed into it. Alt+Enter opens it beside the form.
	await expect(page.getByLabel("L/P anggota 1")).toBeFocused();
	const opened = page.context().waitForEvent("page");
	await page.keyboard.press("Alt+Enter");
	await expect(await opened).toHaveURL(new RegExp(`/keluarga/${family?.id}$`));
	await expect(page.getByLabel("NIK anggota 1")).toHaveValue(nik);
	// The NIK also said when they were born, as staff write it.
	await expect(page.getByLabel("Tanggal lahir anggota 1")).toHaveValue(
		"12-03-1980",
	);
	await expect(page.getByLabel("L/P anggota 1")).toHaveValue("male");

	// The same person's rows in the other tables open it too.
	for (const field of ["Hubungan anggota 1", "Keterangan anggota 1"]) {
		if (field.startsWith("Keterangan")) {
			await page.getByText("Dapat membaca dan keterangan").click();
		}
		await page.getByLabel(field, { exact: true }).focus();
		const again = page.context().waitForEvent("page");
		await page.keyboard.press("Alt+Enter");
		await expect(await again).toHaveURL(new RegExp(`/keluarga/${family?.id}$`));
	}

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

test("signing out asks before a half-typed Family is lost", async ({
	browser,
	page,
}) => {
	// Users of its own, since it ends their sessions.
	const api = await arrange(page.request);
	const { password: admin } = ADMINISTRATORS.village;
	const rt = await anRt(api);
	const name = `Sutrisno ${tag()}`;
	await aFamily(api, rt.id, [{ name, sex: "male", relationship: "head" }]);
	const context = await browser.newContext({
		baseURL: ORIGIN,
		ignoreHTTPSErrors: true,
		storageState: ANONYMOUS,
		viewport: { width: 1280, height: 800 },
	});
	const clerk = await aLinkedUser(api, admin, ["resident.write"]);
	const other = await aLinkedUser(api, admin, ["content.write"]);
	const tab = await context.newPage();
	async function enter({ username, link }: { username: string; link: string }) {
		const password = `${username}-password-123`;
		expect((await redeem(context.request, link, password)).status()).toBe(204);
		await tab.getByLabel("Nama pengguna").fill(username);
		await tab.getByLabel("Kata sandi", { exact: true }).fill(password);
		await tab.getByRole("button", { name: "Masuk", exact: true }).click();
	}
	await tab.goto(`/masuk?ke=/admin/kependudukan/data-awal/rt/${rt.id}`);
	await enter(clerk);
	await expect(tab.getByRole("link", { name })).toBeVisible();
	await tab.getByRole("link", { name: "Tambah keluarga" }).click();
	await tab.getByLabel("Nama anggota 1").fill("Wagiyem");

	const signOut = async () => {
		await tab.getByRole("button", { name: clerk.displayName }).click();
		await tab.getByRole("menuitem", { name: "Keluar" }).click();
	};
	await signOut();
	const ask = tab.getByRole("dialog", { name: "Perubahan belum disimpan" });
	await ask.getByRole("button", { name: "Tetap di sini" }).click();
	await expect(tab.getByLabel("Nama anggota 1")).toHaveValue("Wagiyem");
	await signOut();
	await ask.getByRole("button", { name: "Tinggalkan" }).click();
	await expect(tab).toHaveURL(/\/masuk$/);

	// The next User of the same tab, which was never loaded again, finds
	// nothing: not in the menu, and not by going back.
	await enter(other);
	await expect(tab).toHaveURL(/\/admin$/);
	await expect(tab.getByRole("button", { name: "Kependudukan" })).toHaveCount(
		0,
	);
	for (let step = 0; step < 4; step += 1) {
		await tab.evaluate(() => window.history.back());
		await tab.waitForTimeout(300);
		await expect(tab.getByText(name)).toHaveCount(0);
		if (/data-awal\/rt\/[^/]+$/.test(tab.url())) break;
	}
	await expect(tab).toHaveURL(/data-awal\/rt\/[^/]+$/);
	await expect(tab.getByRole("alert")).toContainText(
		"Anda tidak memiliki hak akses",
	);
	const kept = await tab.evaluate(() => ({
		...localStorage,
		...sessionStorage,
	}));
	expect(JSON.stringify(kept)).not.toContain(name);
	await context.close();
});

test("the late answer of a form that was left disturbs no other one", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const next = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisna", sex: "male", relationship: "head" },
	]);
	await page.goto(editFamily(family.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	let answer = () => {};
	const held = new Promise<void>((resolve) => {
		answer = resolve;
	});
	await page.route(`**${getUpdateFamilyUrl(family.id)}`, async (route) => {
		await held;
		await route.continue();
	});
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	const menu = page.getByRole("navigation", { name: "Menu admin" });
	await menu.getByRole("link", { name: "Data awal" }).click();
	await page.getByRole("button", { name: "Tinggalkan" }).click();
	await page.getByRole("link", { name: next.label }).click();
	await page.getByRole("link", { name: "Tambah keluarga" }).click();
	await page.getByLabel("Nama anggota 1").fill("Wagiyem");
	answer();
	await expect(page.getByText("Keluarga tersimpan.")).toBeVisible();
	await expect(page).toHaveURL(new RegExp(`/rt/${next.id}/baru$`));
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("Wagiyem");
	expect((await stored(api, family.id)).members[0]?.name).toBe("Sutrisno");
});

test("a corrected Family is held once it is saved", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisna", sex: "male", relationship: "head" },
	]);
	await page.goto(editFamily(family.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	const { release } = await holdScreens(page);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await expect(page.getByText("Keluarga tersimpan.")).toBeVisible();
	await expect(page.getByRole("button", { name: "Menyimpan…" })).toBeDisabled();
	// It is saved, so leaving it loses nothing.
	await page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Data awal" })
		.click();
	await expect(
		page.getByRole("dialog", { name: "Perubahan belum disimpan" }),
	).toHaveCount(0);
	release();
	await expect(page).toHaveURL(/\/data-awal$/);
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

// Lets the next `method` to `url` reach the API and loses its answer.
async function loseAnswer(page: Page, url: string, method: string) {
	let lost = false;
	await page.route(url, async (route) => {
		if (lost || route.request().method() !== method) return route.fallback();
		lost = true;
		await route.fetch();
		await route.abort("connectionreset");
	});
}

test("my version stays savable when its answer is lost after another User removed a member", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisna", sex: "male", relationship: "head" },
		{ name: "Wagiyem", sex: "female", relationship: "wife" },
	]);
	await page.goto(editFamily(family.id));
	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	const theirs = await stored(api, family.id);
	await api.put(getUpdateFamilyUrl(family.id), {
		...theirs,
		members: theirs.members.slice(0, 1),
	});
	const save = page.getByRole("button", { name: "Simpan", exact: true });
	await save.click();
	const mine = page.getByRole("button", { name: "Simpan perubahan saya" });
	await expect(mine).toBeVisible();
	await loseAnswer(page, `**${getUpdateFamilyUrl(family.id)}`, "PUT");
	await mine.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	await page.getByLabel("Alamat (jalan atau rumah)").fill("Jl. Melati 7");
	await save.click();
	await expect(page.getByRole("link", { name: "Sutrisno" })).toBeVisible();
	const saved = await stored(api, family.id);
	expect(saved.address).toBe("Jl. Melati 7");
	expect(saved.members.map((member) => member.name)).toEqual([
		"Sutrisno",
		"Wagiyem",
	]);
	expect(saved.members[0]?.id).toBe(theirs.members[0]?.id);
});

test("my version keeps the people of a first save whose answer was lost", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await page.getByLabel("Jumlah anggota").fill("2");
	await typeHead(page, "Sutrisna");
	await page.getByLabel("Nama anggota 2").fill("Wagiyem");
	await page.getByLabel("L/P anggota 2").selectOption("female");
	await page.getByLabel("Hubungan anggota 2").selectOption("wife");
	await loseAnswer(page, FAMILIES, "POST");
	const save = page.getByRole("button", { name: SAVE_NEXT });
	await save.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	const [row] = await familiesOf(api, rt.id);
	const first = await stored(api, row?.id ?? "");
	await api.put(getUpdateFamilyUrl(first.id), {
		...first,
		address: "Jl. Kenanga 1",
	});

	await page.getByLabel("Nama anggota 1").fill("Sutrisno");
	await save.click();
	await page.getByRole("button", { name: "Simpan perubahan saya" }).click();
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("");
	const saved = await stored(api, first.id);
	expect(saved).toMatchObject({ address: null });
	expect(saved.members.map(({ id, name }) => [id, name])).toEqual([
		[first.members[0]?.id, "Sutrisno"],
		[first.members[1]?.id, "Wagiyem"],
	]);
});

test("a NIK put right after a lost save leaves everyone their own record", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const [his, hers] = [aNumber("120380"), aNumber("550783")];
	await page.goto(newFamily(rt.id));
	await page.getByLabel("Jumlah anggota").fill("2");
	await typeHead(page, "Sutrisno");
	await page.getByLabel("Nama anggota 2").fill("Wagiyem");
	await page.getByLabel("L/P anggota 2").selectOption("female");
	await page.getByLabel("Hubungan anggota 2").selectOption("wife");
	// His, in the row below.
	await page.getByLabel("NIK anggota 2").fill(his);
	await loseAnswer(page, FAMILIES, "POST");
	const save = page.getByRole("button", { name: SAVE_NEXT });
	await save.click();
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	const [row] = await familiesOf(api, rt.id);
	const first = await stored(api, row?.id ?? "");

	await page.getByLabel("NIK anggota 1").fill(his);
	await page.getByLabel("NIK anggota 2").fill(hers);
	await save.click();
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("");
	const saved = await stored(api, first.id);
	expect(saved.members.map(({ id, name, nik }) => [id, name, nik])).toEqual([
		[first.members[0]?.id, "Sutrisno", his],
		[first.members[1]?.id, "Wagiyem", hers],
	]);
});

test("a new namesake gets a record of their own in the version I keep", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisno", sex: "male", relationship: "head" },
		{ name: "Siti", sex: "female", relationship: "child" },
	]);
	const [head, siti] = family.members;
	await page.goto(editFamily(family.id));
	await page.getByRole("button", { name: "Hapus Siti" }).click();
	await page
		.getByRole("dialog", { name: "Hapus Siti?" })
		.getByRole("button", { name: "Hapus", exact: true })
		.click();
	await page.getByRole("button", { name: "Tambah anggota" }).click();
	await page.getByLabel("Nama anggota 2").fill("Siti");
	await page.getByLabel("L/P anggota 2").selectOption("female");
	await page.getByLabel("Hubungan anggota 2").selectOption("child");
	await api.put(getUpdateFamilyUrl(family.id), {
		...(await stored(api, family.id)),
		address: "Jl. Kenanga 1",
	});
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await page.getByRole("button", { name: "Simpan perubahan saya" }).click();
	await expect(page.getByRole("link", { name: "Sutrisno" })).toBeVisible();
	const { members } = await stored(api, family.id);
	expect(members.map(({ name }) => name)).toEqual(["Sutrisno", "Siti"]);
	expect(members[0]?.id).toBe(head?.id);
	expect(members[1]?.id).not.toBe(siti?.id);
});

test("somebody who moved to another Family meanwhile is marked and can be left out", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisno", sex: "male", relationship: "head" },
		{ name: "Budi", sex: "male", relationship: "child" },
	]);
	const other = await aFamily(api, rt.id, [
		{ name: "Harto", sex: "male", relationship: "head" },
	]);
	await page.goto(editFamily(family.id));
	await page.getByLabel("Alamat (jalan atau rumah)").fill("Jl. Melati 7");
	await api.post(getTransferResidentUrl(family.members[1]?.id ?? ""), {
		family_id: other.id,
		relationship: "relative",
		updated_at: family.updated_at,
	});
	const save = page.getByRole("button", { name: "Simpan", exact: true });
	await save.click();
	await page.getByRole("button", { name: "Simpan perubahan saya" }).click();
	await expect(
		page.getByText("Orang ini sudah tercatat di keluarga lain."),
	).toBeVisible();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await page.getByRole("button", { name: "Hapus baris ini" }).click();
	const ask = page.getByRole("dialog", { name: "Hapus Budi?" });
	await expect(ask).toContainText("tetap tercatat di keluarganya yang lain");
	await ask.getByRole("button", { name: "Hapus", exact: true }).click();
	await save.click();
	await expect(page.getByRole("link", { name: "Sutrisno" })).toBeVisible();
	expect((await stored(api, family.id)).members).toHaveLength(1);
	expect((await stored(api, other.id)).members).toHaveLength(2);
});

test("a refused own version does not ask about the other one again", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aFamily(api, rt.id, [
		{ name: "Sutrisno", sex: "male", relationship: "head" },
	]);
	await page.goto(editFamily(family.id));
	const address = page.getByLabel("Alamat (jalan atau rumah)");
	await address.fill("NIK 9999 9912 0380 0001");
	await api.put(getUpdateFamilyUrl(family.id), {
		...(await stored(api, family.id)),
		address: "Jl. Kenanga 1",
	});
	const save = page.getByRole("button", { name: "Simpan", exact: true });
	await save.click();
	// What stands in a field is checked after whose version it is.
	await page.getByRole("button", { name: "Simpan perubahan saya" }).click();
	await expect(page.getByText("Jangan tulis NIK atau nomor KK")).toBeVisible();
	await address.fill("Jl. Melati 7");
	await save.click();
	await expect(page.getByRole("link", { name: "Sutrisno" })).toBeVisible();
	expect((await stored(api, family.id)).address).toBe("Jl. Melati 7");
});

test("a list too narrow for its value shows the whole of it", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	const person = page.getByRole("group", { name: "Anggota 1", exact: true });
	await page
		.getByLabel("Pendidikan anggota 1")
		.selectOption({ label: "Akademi/Diploma III/Sarjana Muda" });
	await expect(
		person.locator("span", { hasText: "Akademi/Diploma III/Sarjana Muda" }),
	).toBeVisible();
	// Rows that hold something stay, and the form says so.
	await page.getByLabel("Jumlah anggota").fill("2");
	await page.getByLabel("Nama anggota 2").fill("Wagiyem");
	await page.getByLabel("Jumlah anggota").fill("1");
	await page.keyboard.press("Tab");
	await expect(page.getByText("Baris yang berisi tidak dihapus")).toBeVisible();
	await expect(page.getByLabel("Nama anggota 2")).toHaveValue("Wagiyem");
});

test("an RT closed meanwhile does not take the open form with it", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await page.goto(newFamily(rt.id));
	await typeHead(page, "Sutrisno");
	await api.post(getDeactivateRegionUnitUrl(rt.id));
	const read = page.waitForResponse("**/api/admin/population/progress");
	// Coming back to the tab reads the counts again.
	await page.evaluate(() =>
		window.dispatchEvent(new Event("visibilitychange")),
	);
	await read;
	await page.getByRole("button", { name: SAVE_NEXT }).click();
	await expect(page.getByRole("alert")).toHaveText("RT ini nonaktif.");
	await expect(page.getByLabel("Nama anggota 1")).toHaveValue("Sutrisno");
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
	await page.getByRole("link", { name: "Ubah" }).click();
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

	// Taking it back loses the time of the check, so it asks.
	await tick.click();
	const ask = page.getByRole("dialog", {
		name: "Cabut tanda sudah diperiksa?",
	});
	await ask.getByRole("button", { name: "Batal" }).click();
	await expect(tick).toBeChecked();
	await page
		.getByRole("navigation", { name: "Breadcrumb" })
		.getByRole("link", { name: "Data awal" })
		.click();
	const row = page.getByRole("row").filter({ hasText: rt.label });
	await expect(row.getByText(/^Sudah, hari ini \d\d\.\d\d$/)).toBeVisible();
	await row.getByRole("link", { name: rt.label }).click();
	await tick.click();
	await ask.getByRole("button", { name: "Cabut tanda" }).click();
	await expect(tick).not.toBeChecked();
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
	const api = await arrange(page.request);
	const rt = await anRt(api);
	await aFamily(api, rt.id, [
		{ name: "Sutrisno", sex: "male", relationship: "head" },
	]);
	// Nothing is there to check in this one.
	const empty = await anRt(api);
	// Only these two, since the card has room for the first few.
	await page.route("**/api/admin/dashboard", async (route) => {
		const response = await route.fetch();
		const json = (await response.json()) as Dashboard;
		const rts = json.population?.rts.filter(({ place }) =>
			[rt.id, empty.id].includes(place.rt_id),
		);
		await route.fulfill({
			response,
			json: { ...json, population: { ...json.population, rts } },
		});
	});
	await page.goto("/admin");
	const card = page.getByRole("region", { name: "Data awal penduduk" });
	await expect(card.getByRole("link", { name: /^RT/ })).toHaveText([rt.label]);
	await card.getByRole("link", { name: rt.label }).click();
	await expect(page).toHaveURL(
		new RegExp(`/admin/kependudukan/data-awal/rt/${rt.id}$`),
	);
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
