import { expect, type Page, test } from "@playwright/test";
import type {
	FamilyDetail,
	FamilyInput,
	ResidentDetail,
} from "../src/api/generated/model";
import {
	getDeleteFamilyUrl,
	getGetFamilyUrl,
	getGetPopulationListsUrl,
	getGetPopulationStatusUrl,
	getGetResidentUrl,
	getPrintResidentRecordUrl,
	getPrintResidentsUrl,
	getRevealFamilyUrl,
	getSearchResidentsUrl,
	getTransferResidentUrl,
	getUpdateFamilyUrl,
} from "../src/api/generated/population/population";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	type Api,
	aFamily,
	aNumber,
	anRt,
	arrange,
	aSignedInUser,
	sessionFile,
	tag,
} from "./helpers/arrange";
import { ORIGIN } from "./stack";

// Finding people and Families (D-75), and the page of one of each (D-73).
// Every test has an RT and names of its own.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

const PEOPLE = "/admin/kependudukan/penduduk";
const FAMILIES = "/admin/kependudukan/keluarga";
const HIDDEN = "••••••••••";

const box = (page: Page) =>
	page.getByRole("searchbox", { name: "Cari nama, NIK, nomor KK" });
const rowOf = (page: Page, name: string) =>
	page.getByRole("row").filter({ hasText: name });
// Coming back to the tab reads the screen's data again.
const comeBack = (page: Page) =>
	page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));

function countRequests(page: Page, ending: string): () => number {
	let count = 0;
	page.on("request", (request) => {
		if (request.url().endsWith(ending)) count += 1;
	});
	return () => count;
}

// A word that no other test's people have.
const surname = () =>
	`Q${tag().replace(/\d/g, (digit) => "ghijklmnop".charAt(Number(digit)))}zx`;

// Sutrisno, Wagiyem and Budi, all of one surname.
async function threePeople(api: Api, name: string, rtId: string) {
	const numbers = {
		card: aNumber(),
		sutrisno: aNumber("120380"),
		wagiyem: aNumber("550783"),
	};
	const family = await aFamily(
		api,
		rtId,
		[
			{
				name: `Sutrisno ${name}`,
				sex: "male",
				relationship: "head",
				nik: numbers.sutrisno,
				birth_date: "1980-03-12",
				occupation: 9,
			},
			{
				name: `Wagiyem ${name}`,
				sex: "female",
				relationship: "wife",
				nik: numbers.wagiyem,
				birth_date: "1983-07-15",
			},
			{ name: `Budi ${name}`, sex: "male", relationship: "child" },
		],
		{ card_number: numbers.card, address: "Jl. Melati 7" },
	);
	return { family, numbers };
}

test("a person is found by part of their name, and the results are still there on the way back", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { family, numbers } = await threePeople(api, name, rt.id);
	const reveals = countRequests(page, "/reveal");
	const nothingLeaks = async () => {
		const kept = await page.evaluate(() => ({
			title: document.title,
			address: location.href,
			...localStorage,
			...sessionStorage,
		}));
		const text = JSON.stringify(kept).toLowerCase();
		for (const secret of [name, "sutrisno", ...Object.values(numbers)]) {
			expect(text).not.toContain(secret.toLowerCase());
		}
	};

	await page.goto(PEOPLE);
	await expect(box(page)).toBeFocused();
	// With a letter too few.
	await page.keyboard.type(name.replace("zx", "x"));
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();
	await page.getByRole("button", { name: "Saring" }).click();
	await page.getByLabel("Jenis kelamin").selectOption("male");
	await expect(page.getByText("2 orang", { exact: true })).toBeVisible();
	await expect(rowOf(page, `Budi ${name}`)).toContainText(
		`Anak di keluarga Sutrisno ${name}`,
	);
	await expect(rowOf(page, `Sutrisno ${name}`).last()).toContainText(HIDDEN);
	await nothingLeaks();

	await page.getByRole("link", { name: `Sutrisno ${name}` }).click();
	await expect(
		page.getByRole("heading", { level: 1, name: `Sutrisno ${name}` }),
	).toBeVisible();
	await expect(page).toHaveURL(
		new RegExp(`${PEOPLE}/${family.members[0]?.id}$`),
	);
	await expect(page).toHaveTitle(/^Data warga/);
	const facts = page.locator("dl").first();
	await expect(facts).not.toContainText(numbers.sutrisno);
	expect(reveals()).toBe(0);
	await page.getByRole("button", { name: "Tampilkan nomor" }).dblclick();
	await expect(facts).toContainText(numbers.sutrisno);
	await expect(facts).toContainText(numbers.card);
	await nothingLeaks();

	// Another look at the same page is no second reveal.
	const again = page.waitForResponse(
		`**${getGetResidentUrl(family.members[0]?.id ?? "")}`,
	);
	await comeBack(page);
	await again;
	await expect(facts).toContainText(numbers.sutrisno);
	await page.getByRole("button", { name: "Sembunyikan nomor" }).click();
	await expect(facts).not.toContainText(numbers.sutrisno);
	await page.getByRole("button", { name: "Tampilkan nomor" }).click();
	await expect(facts).toContainText(numbers.sutrisno);
	expect(reveals()).toBe(1);

	await page.goBack();
	await expect(box(page)).toHaveValue(name.replace("zx", "x"));
	await expect(page.getByText("2 orang", { exact: true })).toBeVisible();
	await expect(page.getByRole("button", { name: "Saring (1)" })).toBeVisible();
	await page.getByRole("button", { name: "Hapus saringan" }).click();
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();
	// The next visit of the page asks again.
	await page.getByRole("link", { name: `Sutrisno ${name}` }).click();
	await expect(
		page.getByRole("button", { name: "Tampilkan nomor" }),
	).toBeVisible();
	await expect(facts).not.toContainText(numbers.sutrisno);

	// After a reload nothing is left of the search.
	await page.goto(PEOPLE);
	await expect(box(page)).toHaveValue("");
});

test("numbers that changed since they were shown are hidden again", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const { family, numbers } = await threePeople(api, surname(), rt.id);
	await page.goto(`${PEOPLE}/${family.members[0]?.id}`);
	await page.getByRole("button", { name: "Tampilkan nomor" }).click();
	const facts = page.locator("dl").first();
	await expect(facts).toContainText(numbers.sutrisno);
	const form = await api.post<object>(getRevealFamilyUrl(family.id));
	await api.put(getUpdateFamilyUrl(family.id), {
		...form,
		card_number: aNumber(),
	});
	await comeBack(page);
	await expect(
		page.getByRole("button", { name: "Tampilkan nomor" }),
	).toBeVisible();
	await expect(facts).not.toContainText(numbers.sutrisno);
	await expect(facts).toContainText(HIDDEN);
});

test("a full number finds its owner and the Family, a part of it nobody", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { numbers } = await threePeople(api, name, rt.id);
	await page.goto(PEOPLE);
	await box(page).fill(numbers.wagiyem);
	await expect(page.getByText("1 orang", { exact: true })).toBeVisible();
	await expect(
		page.getByRole("link", { name: `Wagiyem ${name}` }),
	).toBeVisible();
	await box(page).fill(numbers.wagiyem.slice(0, 15));
	await expect(
		page.getByText("NIK dan nomor KK dicari lengkap, 16 angka."),
	).toBeVisible();
	await box(page).fill(numbers.card);
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();

	await page.goto(FAMILIES);
	await box(page).fill(numbers.wagiyem);
	await expect(page.getByText("1 keluarga", { exact: true })).toBeVisible();
	// The row says why it is there.
	await box(page).fill(`budi ${name}`);
	const row = rowOf(page, `Sutrisno ${name}`);
	await expect(row.getByText(HIDDEN)).toBeVisible();
	await expect(row).toContainText(`Anggota: Budi ${name}`);
	await box(page).fill(numbers.card.replace(/(.{4})(?=.)/g, "$1."));
	await expect(row).not.toContainText("Anggota:");
	await expect(row).toBeVisible();
});

test("a place narrows what the next one offers, and ages are a range", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	await threePeople(api, name, rt.id);
	await page.goto(PEOPLE);
	await expect(page.getByText(/^[\d.]+ orang$/)).toBeVisible();
	await page.getByRole("button", { name: "Saring" }).click();
	await page.getByLabel("Dusun").selectOption({ label: `Dusun ${rt.hamlet}` });
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();
	const rts = page.getByLabel("RT", { exact: true });
	await expect(rts.locator("option")).toHaveText(["Semua", rt.label]);
	await rts.selectOption({ label: rt.label });
	await page.getByLabel("Umur dari").fill("40");
	await expect(page.getByText("2 orang", { exact: true })).toBeVisible();
	await page.getByLabel("Umur sampai").fill("30");
	await expect(page.getByRole("alert")).toContainText("Umur sampai harus");
	await page.getByLabel("Umur sampai").fill("120");
	await expect(page.getByText("2 orang", { exact: true })).toBeVisible();
	await page.getByLabel("Pekerjaan").selectOption("Petani/Pekebun");
	await expect(page.getByText("1 orang", { exact: true })).toBeVisible();
	await expect(page.getByRole("button", { name: "Saring (4)" })).toBeVisible();
	// Another Hamlet has other RTs.
	await page.getByLabel("Dusun").selectOption("");
	await expect(rts).toHaveValue("");
});

test("who may only read sees no full number and no change", async ({
	browser,
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { family } = await threePeople(api, name, rt.id);
	const context = await browser.newContext({
		baseURL: ORIGIN,
		ignoreHTTPSErrors: true,
		storageState: ANONYMOUS,
		viewport: { width: 1280, height: 800 },
	});
	await aSignedInUser(context.request, api, ADMINISTRATORS.village.password, [
		"resident.read",
	]);
	const reader = await context.newPage();
	await reader.goto(`${PEOPLE}/${family.members[0]?.id}`);
	await expect(reader.locator("dl").first()).toContainText(HIDDEN);
	await expect(reader.locator("#konten").getByRole("button")).toHaveCount(0);
	await reader.getByRole("link", { name: "Lihat keluarga" }).click();
	await expect(
		reader.getByRole("heading", {
			level: 1,
			name: `Keluarga Sutrisno ${name}`,
		}),
	).toBeVisible();
	await expect(reader.getByText("Anggota (3)")).toBeVisible();
	await expect(reader.locator("#konten").getByRole("button")).toHaveCount(0);
	await expect(reader.getByRole("link", { name: "Ubah" })).toHaveCount(0);
	await context.close();
});

test("once the data is locked, no change is offered", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const { family } = await threePeople(api, surname(), rt.id);
	let locked = false;
	await page.route(`**${getGetPopulationStatusUrl()}`, (route) =>
		route.fulfill({ json: { mode: "demo", locked } }),
	);
	const changes = page
		.getByRole("button", { name: /^(Pindahkan|Hapus|Menu)/ })
		.or(page.getByRole("link", { name: /^(Ubah|Tambah|Impor)/ }));
	const screens = [
		`${PEOPLE}/${family.members[1]?.id}`,
		`${FAMILIES}/${family.id}`,
		`/admin/kependudukan/data-awal/rt/${rt.id}`,
		"/admin/kependudukan/data-awal",
	];
	for (const path of screens) {
		locked = false;
		await page.goto(path);
		await expect(changes.first(), path).toBeVisible();
		locked = true;
		await page.reload();
		await expect(page.locator('[data-slot="skeleton"]')).toHaveCount(0);
		await page.waitForLoadState("networkidle");
		await expect(changes, path).toHaveCount(0);
	}
	await page.goto(screens[2] ?? "");
	await expect(
		page.getByRole("checkbox", { name: "Sudah diperiksa ketua RT" }),
	).toBeDisabled();
});

async function moveTo(page: Page, name: string, relationship: string) {
	const ask = page.getByRole("dialog");
	await ask.getByLabel("Keluarga tujuan").fill(name);
	await ask.getByRole("button", { name }).click();
	const choice = ask.getByLabel("Hubungan dengan kepala keluarga");
	await expect(choice).toBeFocused();
	// There is a head already.
	await expect(choice.locator('option[value="head"]')).toHaveCount(0);
	await choice.selectOption({ label: relationship });
	await ask.getByRole("button", { name: "Pindahkan", exact: true }).click();
	return ask;
}

test("a person moves to another Family, and an empty one goes", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { family } = await threePeople(api, name, rt.id);
	const other = await aFamily(api, rt.id, [
		{ name: `Harto ${name}`, sex: "male", relationship: "head" },
	]);
	const [head, wife, child] = family.members;

	// The head leads the others, so somebody else has to first.
	await page.goto(`${PEOPLE}/${head?.id}`);
	const move = page.getByRole("button", { name: "Pindahkan ke keluarga lain" });
	await move.click();
	const ask = page.getByRole("dialog");
	await expect(ask).toContainText("Pilih dulu kepala yang baru");
	await expect(ask.getByRole("link", { name: "Ubah keluarga" })).toBeVisible();
	await ask.getByRole("button", { name: "Batal" }).click();

	// From the person's page, which then shows the new Family.
	await page.goto(`${PEOPLE}/${child?.id}`);
	await move.click();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await moveTo(page, `Harto ${name}`, "Menantu");
	await expect(ask).toHaveCount(0);
	await expect(
		page.getByText(`Menantu di keluarga Harto ${name}`),
	).toBeVisible();
	const now = await api.get<ResidentDetail>(getGetResidentUrl(child?.id ?? ""));
	expect(now.family.id).toBe(other.id);

	// From the Family's page, and the answer is lost on its way.
	await page.goto(`${FAMILIES}/${family.id}`);
	await expect(page.getByText("Anggota (2)")).toBeVisible();
	await page.getByRole("button", { name: `Menu Wagiyem ${name}` }).click();
	await page
		.getByRole("menuitem", { name: "Pindahkan ke keluarga lain" })
		.click();
	await page.route(
		`**${getTransferResidentUrl(wife?.id ?? "")}`,
		async (route) => {
			await route.fetch();
			await route.abort("connectionreset");
		},
		{ times: 1 },
	);
	await moveTo(page, `Harto ${name}`, "Famili Lain");
	await expect(ask).toHaveCount(0);
	await expect(page.getByText("Anggota (1)")).toBeVisible();

	// The last one takes the old Family with them.
	await page.getByRole("button", { name: `Menu Sutrisno ${name}` }).click();
	await page
		.getByRole("menuitem", { name: "Pindahkan ke keluarga lain" })
		.click();
	await expect(ask).toContainText("ikut dihapus");
	await moveTo(page, `Harto ${name}`, "Orang Tua");
	await expect(page).toHaveURL(new RegExp(`${FAMILIES}/${other.id}$`));
	await expect(page.getByText("Anggota (4)")).toBeVisible();
	const { status } = await page.evaluate(
		async (url) => ({ status: (await fetch(url)).status }),
		getGetFamilyUrl(family.id),
	);
	expect(status).toBe(404);
});

test("a move is tried again after the Family changed meanwhile", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { family } = await threePeople(api, name, rt.id);
	await aFamily(api, rt.id, [
		{ name: `Harto ${name}`, sex: "male", relationship: "head" },
	]);
	await page.goto(`${PEOPLE}/${family.members[2]?.id}`);
	await page
		.getByRole("button", { name: "Pindahkan ke keluarga lain" })
		.click();
	const form = await api.post<object>(getRevealFamilyUrl(family.id));
	await api.put(getUpdateFamilyUrl(family.id), {
		...form,
		address: "Jl. Kenanga 1",
	});
	const read = page.waitForResponse(
		`**${getGetResidentUrl(family.members[2]?.id ?? "")}`,
	);
	const ask = await moveTo(page, `Harto ${name}`, "Anak");
	await expect(ask.getByRole("alert")).toContainText("baru saja diubah");
	await read;
	await ask.getByRole("button", { name: "Pindahkan", exact: true }).click();
	await expect(ask).toHaveCount(0);
	await expect(page.getByText(`Anak di keluarga Harto ${name}`)).toBeVisible();
});

test("a Family typed twice is found and deleted", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const kept = await threePeople(api, name, rt.id);
	const twice = await aFamily(api, rt.id, [
		{ name: `Sutrisno ${name}`, sex: "male", relationship: "head" },
	]);
	await page.goto(FAMILIES);
	await box(page).fill(name);
	await expect(page.getByText("2 keluarga", { exact: true })).toBeVisible();
	await page
		.getByRole("row")
		.filter({ hasText: `Sutrisno ${name}` })
		.filter({ hasNotText: "Jl. Melati 7" })
		.getByRole("link")
		.click();
	await expect(page).toHaveURL(new RegExp(`${FAMILIES}/${twice.id}$`));
	await expect(page).toHaveTitle(/^Data keluarga/);
	await page.getByRole("button", { name: "Hapus keluarga" }).click();
	const ask = page.getByRole("dialog", {
		name: `Hapus keluarga Sutrisno ${name}?`,
	});
	await expect(ask).toContainText("Satu orang di dalamnya ikut dihapus");
	await ask.getByRole("button", { name: "Batal" }).click();
	await expect(ask).toHaveCount(0);
	await page.getByRole("button", { name: "Hapus keluarga" }).click();
	await ask.getByRole("button", { name: "Hapus keluarga" }).click();
	await expect(page).toHaveURL(new RegExp(`${FAMILIES}$`));
	await expect(page.getByText("1 keluarga", { exact: true })).toBeVisible();
	const left = await api.get<FamilyDetail>(getGetFamilyUrl(kept.family.id));
	expect(left.members).toHaveLength(3);
});

test("the Family to delete changed meanwhile, so the dialog asks again", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { family } = await threePeople(api, name, rt.id);
	await page.goto(`${FAMILIES}/${family.id}`);
	await page.getByRole("button", { name: "Hapus keluarga" }).click();
	const ask = page.getByRole("dialog");
	await expect(ask).toContainText("3 orang di dalamnya");
	const form = await api.post<FamilyInput>(getRevealFamilyUrl(family.id));
	await api.put(getUpdateFamilyUrl(family.id), {
		...form,
		members: [
			...form.members,
			{ name: `Kartini ${name}`, sex: "female", relationship: "child" },
		],
	});
	const confirm = ask.getByRole("button", { name: "Hapus keluarga" });
	await confirm.click();
	await expect(ask.getByRole("alert")).toContainText("baru saja diubah");
	await expect(ask).toContainText("4 orang di dalamnya");
	await expect(ask).toContainText(`Kartini ${name}`);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// A press that fails for another reason says so, the warning still there.
	await page.route(
		`**${getDeleteFamilyUrl(family.id)}`,
		(route) => route.abort("connectionreset"),
		{ times: 1 },
	);
	await confirm.click();
	await expect(
		ask.getByRole("alert").filter({ hasText: "Koneksi terputus" }),
	).toBeVisible();

	// Now it goes, though the answer is lost, and the next press finds it gone.
	const lost = page.waitForEvent("requestfailed");
	await page.route(
		`**${getDeleteFamilyUrl(family.id)}`,
		async (route) => {
			await route.fetch();
			await route.abort("connectionreset");
		},
		{ times: 1 },
	);
	await confirm.click();
	await lost;
	await expect(confirm).toBeEnabled();
	await expect(page).toHaveURL(new RegExp(`${FAMILIES}/${family.id}$`));
	await confirm.click();
	await expect(page).toHaveURL(new RegExp(`${FAMILIES}$`));
	await expect(page.getByText("Keluarga dihapus.")).toBeVisible();
});

test("recorded data never looks empty because the lists did not come", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	const { family } = await threePeople(api, name, rt.id);
	const [head] = family.members;
	let down = true;
	await page.route(`**${getGetPopulationListsUrl()}`, (route) =>
		down ? route.abort("connectionreset") : route.continue(),
	);
	const again = page.getByRole("button", { name: "Coba lagi" });

	await page.goto(PEOPLE);
	await box(page).fill(name);
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();
	await page.getByRole("button", { name: "Saring" }).click();
	await expect(again).toHaveCount(2);

	await page.goto(`${FAMILIES}/${family.id}`);
	await expect(page.getByRole("alert")).toContainText("Koneksi terputus");
	await expect(page.getByText("Belum diisi")).toHaveCount(0);

	await page.goto(`${PEOPLE}/${head?.id}`);
	await expect(again).toBeVisible();
	await expect(page.getByText("Belum diisi")).toHaveCount(0);
	expect((await analyzeAxe(page)).violations).toEqual([]);
	down = false;
	await again.click();
	await expect(page.getByText("Petani/Pekebun")).toBeVisible();

	// A value of a newer release is not an empty one either.
	await page.route(`**${getGetResidentUrl(head?.id ?? "")}`, async (route) => {
		const response = await route.fetch();
		const json = (await response.json()) as ResidentDetail;
		json.resident.unknown_fields = ["religion"];
		await route.fulfill({ response, json });
	});
	await page.reload();
	await expect(
		page.getByText("Tidak dikenal di versi aplikasi ini"),
	).toHaveCount(1);
});

test.describe("on a phone", () => {
	test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

	test("a person is three taps and a name away", async ({ page }) => {
		const api = await arrange(page.request);
		const rt = await anRt(api);
		const name = surname();
		const { numbers } = await threePeople(api, name, rt.id);
		await page.goto("/admin");
		await page.getByRole("link", { name: "Cari penduduk" }).tap();
		await box(page).fill(`sutrisno ${name}`);
		const row = page.locator("#konten li").filter({ hasText: "Kepala" });
		await expect(row.first()).toContainText(rt.label);
		// Anywhere on it.
		await row.first().tap({ position: { x: 300, y: 50 } });
		await expect(
			page.getByText(`Kepala Keluarga · ${rt.label}`),
		).toBeInViewport();
		await page.getByRole("button", { name: "Tampilkan nomor" }).tap();
		await expect(page.getByText(numbers.sutrisno)).toBeInViewport();
	});

	test("the end of the filters leads to the list", async ({ page }) => {
		const api = await arrange(page.request);
		const rt = await anRt(api);
		const name = surname();
		await threePeople(api, name, rt.id);
		await page.goto(PEOPLE);
		await box(page).fill(name);
		await page.getByRole("button", { name: "Saring" }).tap();
		await page.getByLabel("Jenis kelamin").selectOption("male");
		await page.getByRole("button", { name: "Lihat 2 orang" }).tap();
		await expect(page.getByLabel("Jenis kelamin")).toHaveCount(0);
		await expect(
			page.getByRole("button", { name: "Saring (1)" }),
		).toBeFocused();
		await expect(
			page.getByRole("link", { name: `Sutrisno ${name}` }),
		).toBeInViewport();
	});
});

for (const width of [1280, 390]) {
	test(`the lists and the pages pass axe and fit ${width} px`, async ({
		page,
	}) => {
		await page.setViewportSize({ width, height: 800 });
		const api = await arrange(page.request);
		const rt = await anRt(api);
		const { family } = await threePeople(
			api,
			`Kusumaningrat Adiwijaya ${surname()}`,
			rt.id,
		);
		const passes = async (what: string) => {
			await expect(page.locator('[data-slot="skeleton"]')).toHaveCount(0);
			expect((await analyzeAxe(page)).violations, what).toEqual([]);
			const sideways = await page.evaluate(
				() =>
					document.documentElement.scrollWidth -
					document.documentElement.clientWidth,
			);
			expect(sideways, what).toBeLessThanOrEqual(0);
		};
		for (const path of [PEOPLE, FAMILIES]) {
			await page.goto(path);
			await page.getByRole("button", { name: "Saring" }).click();
			await expect(page.getByLabel("Dusun")).toBeVisible();
			await passes(path);
		}
		await page.goto(`${PEOPLE}/${family.members[0]?.id}`);
		await page.getByRole("button", { name: "Tampilkan nomor" }).click();
		await expect(
			page.getByRole("button", { name: "Sembunyikan nomor" }),
		).toBeVisible();
		await passes("a person");
		await page.goto(`${FAMILIES}/${family.id}`);
		await expect(page.getByText("Anggota (3)")).toBeVisible();
		await passes("a Family");
	});
}

// The API as after ten minutes without the password, once.
const requireSudoOnce = (page: Page, url: string) =>
	page.route(
		`**${url}`,
		(route) =>
			route.fulfill({
				status: 403,
				contentType: "application/problem+json",
				body: JSON.stringify({
					type: "about:blank",
					title: "Forbidden",
					status: 403,
					code: "sudo_required",
				}),
			}),
		{ times: 1 },
	);

// What a press of "Siapkan PDF" sent, once a PDF came back.
async function printed(page: Page, url: string, press: () => Promise<void>) {
	const answered = page.waitForResponse(
		(response) => response.url().endsWith(url) && response.status() === 200,
	);
	await press();
	const response = await answered;
	expect(response.headers()["content-type"]).toBe("application/pdf");
	return response.request().postDataJSON() as Record<string, unknown>;
}

test("the list that was filtered is printed under a title", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	await threePeople(api, name, rt.id);
	await page.goto(PEOPLE);
	await box(page).fill(name);
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();

	await page.getByRole("button", { name: "Cetak daftar" }).click();
	const ask = page.getByRole("dialog", { name: "Cetak daftar" });
	await ask.getByLabel("Judul").fill("Balita Dusun Mawar");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	const sent = await printed(page, getPrintResidentsUrl(), () =>
		// From the keyboard.
		ask.getByLabel("Judul").press("Enter"),
	);
	expect(sent).toEqual({
		filter: { text: name },
		title: "Balita Dusun Mawar",
		with_numbers: false,
		paper: "f4",
	});
	const link = ask.getByRole("link", { name: "Buka PDF" });
	await expect(link).toBeFocused();
	await expect(link).toHaveAttribute("href", /^blob:/);
	// Another title is another print.
	await ask.getByLabel("Judul").fill("Balita");
	await expect(link).toHaveCount(0);

	// It stays for this list, and not for another one.
	const close = () =>
		ask.getByRole("button", { name: "Tutup" }).first().click();
	const open = () => page.getByRole("button", { name: "Cetak daftar" }).click();
	await close();
	await open();
	await expect(ask.getByLabel("Judul")).toHaveValue("Balita");
	await close();
	const asked = page.waitForResponse((response) =>
		response.url().endsWith(getSearchResidentsUrl()),
	);
	await box(page).fill(`Sutrisno ${name}`);
	await asked;
	await open();
	await expect(ask.getByLabel("Judul")).toHaveValue("");
});

test("a list with numbers asks for the password, on a phone too", async ({
	page,
}) => {
	await page.setViewportSize({ width: 390, height: 780 });
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const name = surname();
	await threePeople(api, name, rt.id);
	await page.goto(PEOPLE);
	await box(page).fill(name);
	await expect(page.getByText("3 orang", { exact: true })).toBeVisible();

	await page.getByRole("button", { name: "Cetak daftar" }).click();
	const ask = page.getByRole("dialog", { name: "Cetak daftar" });
	await ask.getByRole("checkbox", { name: "Sertakan NIK" }).check();
	const make = ask.getByRole("button", { name: "Siapkan PDF" });
	const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });

	// Closing the password dialog is a change of mind, not an error, and the
	// print dialog stays.
	await requireSudoOnce(page, getPrintResidentsUrl());
	await make.click();
	await expect(sudo.getByLabel("Kata sandi")).toBeFocused();
	await page.keyboard.press("Escape");
	await expect(sudo).toHaveCount(0);
	await expect(ask).toBeVisible();
	await expect(make).toBeEnabled();
	await expect(ask.getByRole("alert")).toHaveCount(0);

	await requireSudoOnce(page, getPrintResidentsUrl());
	await make.click();
	await sudo.getByLabel("Kata sandi").fill(ADMINISTRATORS.village.password);
	const sent = await printed(page, getPrintResidentsUrl(), () =>
		sudo.getByLabel("Kata sandi").press("Enter"),
	);
	expect(sent).toMatchObject({ with_numbers: true });
	await expect(ask.getByRole("link", { name: "Buka PDF" })).toBeFocused();

	// Opened again, it asks for no numbers until ticked.
	await ask.getByRole("button", { name: "Tutup" }).first().click();
	await page.getByRole("button", { name: "Cetak daftar" }).click();
	await expect(
		ask.getByRole("checkbox", { name: "Sertakan NIK" }),
	).not.toBeChecked();
});

test("a list nobody is on says so", async ({ page }) => {
	await page.goto(PEOPLE);
	await box(page).fill(surname());
	await expect(page.getByText("0 orang", { exact: true })).toBeVisible();
	await page.getByRole("button", { name: "Cetak daftar" }).click();
	const ask = page.getByRole("dialog", { name: "Cetak daftar" });
	await ask.getByRole("button", { name: "Siapkan PDF" }).click();
	await expect(ask.getByRole("alert")).toHaveText(
		"Tidak ada penduduk yang cocok dengan pencarian dan saringan ini.",
	);
});

test("one person's data and history are printed for them", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const { family } = await threePeople(api, surname(), rt.id);
	const id = family.members[1]?.id ?? "";
	await page.goto(`${PEOPLE}/${id}`);
	await page.getByRole("button", { name: "Cetak data dan riwayat" }).click();
	const ask = page.getByRole("dialog", { name: "Cetak data dan riwayat" });
	await expect(ask).toContainText("Periksa dulu identitas peminta.");
	expect((await analyzeAxe(page)).violations).toEqual([]);

	const url = getPrintResidentRecordUrl(id);
	await requireSudoOnce(page, url);
	await ask.getByRole("button", { name: "Siapkan PDF" }).click();
	const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });
	await sudo.getByLabel("Kata sandi").fill(ADMINISTRATORS.village.password);
	const sent = await printed(page, url, () =>
		sudo.getByRole("button", { name: "Konfirmasi" }).click(),
	);
	expect(sent).toEqual({ paper: "f4" });
	await expect(ask.getByRole("link", { name: "Buka PDF" })).toBeVisible();
});

test("without the numbers' Permission, no print holds them", async ({
	page,
	browser,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const { family } = await threePeople(api, surname(), rt.id);
	const context = await browser.newContext({
		storageState: ANONYMOUS,
		ignoreHTTPSErrors: true,
		baseURL: ORIGIN,
	});
	await aSignedInUser(context.request, api, ADMINISTRATORS.village.password, [
		"resident.read",
	]);
	const reader = await context.newPage();
	await reader.goto(`${PEOPLE}/${family.members[0]?.id}`);
	await expect(reader.getByRole("heading", { level: 1 })).toContainText(
		"Sutrisno",
	);
	await expect(
		reader.getByRole("button", { name: "Cetak data dan riwayat" }),
	).toHaveCount(0);
	await reader.goto(PEOPLE);
	await reader.getByRole("button", { name: "Cetak daftar" }).click();
	const ask = reader.getByRole("dialog", { name: "Cetak daftar" });
	await expect(ask.getByLabel("Judul")).toBeVisible();
	await expect(ask.getByRole("checkbox")).toHaveCount(0);
	await context.close();
});
