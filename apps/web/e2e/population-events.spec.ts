import { randomUUID } from "node:crypto";
import {
	expect,
	type Locator,
	type Page,
	type Request,
	test,
} from "@playwright/test";
import type {
	ChangeDetail,
	ChangePage,
	FamilyDetail,
	MemberInput,
	MonthLine,
	PopulationStatus,
	ResidentDetail,
} from "../src/api/generated/model";
import {
	getGetFamilyUrl,
	getGetPopulationStatusUrl,
	getGetResidentUrl,
	getListChangesUrl,
	getListMonthsUrl,
	getMoveFamiliesUrl,
	getRecordArrivalUrl,
	getRecordBirthUrl,
	getRecordDeathUrl,
	getRecordDepartureUrl,
	getVoidChangeUrl,
} from "../src/api/generated/population/population";
import { getDeactivateRegionUnitUrl } from "../src/api/generated/region/region";
import {
	type Api,
	aNumber,
	anRt,
	arrange,
	sessionFile,
	tag,
} from "./helpers/arrange";
import { holdScreens, onlyReading, passes } from "./helpers/pages";

// What is recorded after the lock (D-73, D-80). population-locked.spec.ts has
// locked the Baseline for good. Every test has Families of its own, which came
// to the Village long before anything else happens to them.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

const FAMILIES = "/admin/kependudukan/keluarga";
const PEOPLE = "/admin/kependudukan/penduduk";
const EVENTS = "/admin/kependudukan/peristiwa";
const CAME = "2020-01-05";
// As staff type them, both after `CAME`.
const EARLIER = "03-02-2021";
const LATER = "04-03-2021";
const FINAL =
	"Setelah disimpan, catatan ini tidak dapat diubah lagi, hanya dapat dibatalkan dengan alasan.";

test.beforeEach(async ({ page }) => {
	const api = await arrange(page.request);
	const status = await api.get<PopulationStatus>(getGetPopulationStatusUrl());
	expect(status.locked, "population-locked ran before").toBe(true);
});

type Someone = Pick<MemberInput, "name" | "sex" | "relationship"> &
	Partial<MemberInput>;

/** A couple with a son, whose names nobody else has. */
function people(): [Someone, Someone, Someone] {
	const own = tag();
	return [
		{
			name: `Sutrisno ${own}`,
			sex: "male",
			relationship: "head",
			birth_date: "1980-03-12",
		},
		{
			name: `Wagiyem ${own}`,
			sex: "female",
			relationship: "wife",
			birth_date: "1983-07-15",
		},
		{
			name: `Budi ${own}`,
			sex: "male",
			relationship: "child",
			birth_date: "2009-01-02",
		},
	];
}

const readFamily = (api: Api, id: string) =>
	api.get<FamilyDetail>(getGetFamilyUrl(id));

const header = (happened_on: string) => ({ id: randomUUID(), happened_on });

/** A Family that is there after the lock: it arrived. */
async function aHousehold(
	api: Api,
	rtId: string,
	members: Someone[] = people(),
	card: { card_number?: string; address?: string } = {},
): Promise<FamilyDetail> {
	const id = randomUUID();
	await api.post(getRecordArrivalUrl(), {
		header: header(CAME),
		family: {
			new: {
				id,
				updated_at: null,
				rt_id: rtId,
				members: members.map((member) => ({ citizenship: "wni", ...member })),
				...card,
			},
		},
	});
	return readFamily(api, id);
}

/** Those of `members` leave the Village. */
const leaves = (
	api: Api,
	family: FamilyDetail,
	members: string[],
	on: string,
) =>
	api.post<ChangeDetail>(getRecordDepartureUrl(), {
		header: header(on),
		family: family.id,
		updated_at: family.updated_at,
		residents: members,
	});

/** The changes of a Family, the latest first. */
const changesOf = async (api: Api, family_id: string) =>
	(
		await api.post<ChangePage>(getListChangesUrl(), {
			filter: { family_id },
		})
	).changes;

/** Starts to record something from the Family's page. */
async function record(page: Page, family: string, what: string) {
	await page.goto(`${FAMILIES}/${family}`);
	await page.getByRole("button", { name: "Catat perubahan" }).click();
	await page.getByRole("menuitem", { name: what }).click();
}

const save = (page: Page) =>
	page.getByRole("button", { name: "Simpan", exact: true }).click();

/** The Family's page once a save has led there. */
const onFamilyPage = (page: Page, id: string) =>
	expect(page).toHaveURL(new RegExp(`${FAMILIES}/${id}$`));

/** Keeps every answer from `url` until the function it gives is called. */
async function hold(page: Page, url: string): Promise<() => void> {
	let release = () => {};
	const held = new Promise<void>((resolve) => {
		release = resolve;
	});
	await page.route(url, async (route) => {
		await held;
		await route.continue();
	});
	return release;
}

/** What the page has sent to `url` so far. */
function requestsTo(page: Page, url: string): Request[] {
	const sent: Request[] = [];
	page.on("request", (request) => {
		if (request.url().endsWith(url)) sent.push(request);
	});
	return sent;
}

/** Where somebody presses twice, whatever the button says the second time. */
async function pressTwice(page: Page, button: Locator, between: Locator) {
	const box = await button.boundingBox();
	expect(box).not.toBeNull();
	const { x, y, width, height } = box ?? { x: 0, y: 0, width: 0, height: 0 };
	const press = () => page.mouse.click(x + width / 2, y + height / 2);
	await press();
	await expect(between).toBeVisible();
	await press();
}

const rowOf = (page: Page, name: string): Locator =>
	page
		.getByRole("region", { name: "Anggota" })
		.getByRole("row")
		.filter({ hasText: name });

// Every name and number that a test here makes up.
const RESIDENT = /sutrisno|wagiyem|budi|rini|karto|siti|99\d{14}/i;

const nothingStored = async (page: Page) => {
	const kept = await page.evaluate(async () => ({
		...localStorage,
		...sessionStorage,
		databases: await indexedDB.databases(),
	}));
	expect(JSON.stringify(kept)).not.toMatch(RESIDENT);
	expect(page.url()).not.toMatch(RESIDENT);
	expect(await page.title()).not.toMatch(RESIDENT);
};

test("Peristiwa is in the menu, and says what happened to whom", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [, , budi] = family.members;
	await leaves(api, family, [budi?.id ?? ""], "2021-03-04");
	await page.goto(PEOPLE);
	await page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Peristiwa" })
		.click();
	await expect(
		page.getByRole("heading", { level: 1, name: "Peristiwa" }),
	).toBeVisible();
	await page.getByRole("button", { name: "Catat perubahan" }).click();
	await expect(page.getByRole("menuitem")).toHaveText([
		"Kelahiran",
		"Kematian",
		"Kedatangan",
		"Kepindahan",
		"Pisah atau gabung keluarga",
	]);
	await page.keyboard.press("Escape");
	// Another RT is for whole Families, which are chosen in their list.
	const main = page.getByRole("main");
	await expect(main).toContainText("Pindah RT dicatat dari daftar keluarga.");
	await expect(
		main.getByRole("link", { name: "daftar keluarga" }),
	).toHaveAttribute("href", FAMILIES);
	await page.getByLabel("Jenis").selectOption({ label: "Kepindahan" });
	const row = page.getByRole("row").filter({ hasText: budi?.name });
	await expect(row).toContainText("Kepindahan");
	await expect(row).toContainText("04-03-2021");
	// Those who stay did not go anywhere.
	await expect(row).not.toContainText("Wagiyem");
	await passes(page, "Peristiwa");

	await row.getByRole("link").click();
	await expect(
		page.getByRole("heading", { level: 1, name: "Kepindahan" }),
	).toBeVisible();
	await expect(page).toHaveTitle(/^Catatan peristiwa/);
	await passes(page, "one event");
	await page.getByRole("link", { name: budi?.name }).click();
	await expect(page).toHaveURL(new RegExp(`${PEOPLE}/${budi?.id}$`));
	const events = page.getByRole("region", {
		name: "Peristiwa dan perpindahan",
	});
	await expect(events).toContainText("05-01-2020");
	await expect(events).toContainText("Kedatangan");
	await expect(events).toContainText("04-03-2021");
	await passes(page, "a person's events");
});

test("a list of events that does not come says so", async ({ page }) => {
	const url = `**${getListChangesUrl()}`;
	await page.route(url, (route) => route.abort());
	await page.goto(EVENTS);
	await expect(page.getByRole("main").getByRole("alert")).toBeVisible();
});

test("a birth takes the parents' names from the Family", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const [sutrisno, wagiyem, budi] = people();
	const family = await aHousehold(api, rt.id, [sutrisno, wagiyem, budi]);
	await record(page, family.id, "Kelahiran");
	await expect(
		page.getByRole("heading", { level: 1, name: "Catat kelahiran" }),
	).toBeVisible();

	// It says beforehand what is final. The lock has been for long.
	await expect(page.getByText(FINAL)).toHaveText(FINAL);

	// Nothing is taken for granted about the day.
	const date = page.getByLabel("Tanggal lahir");
	await expect(date).toHaveValue("");
	const father = page.getByLabel("Nama ayah");
	const mother = page.getByLabel("Nama ibu");
	await expect(father).toHaveValue(sutrisno.name);
	await expect(mother).toHaveValue(wagiyem.name);
	// The head's grandchild has other parents.
	const relationship = page.getByLabel("Hubungan dengan kepala keluarga");
	await relationship.selectOption({ label: "Cucu" });
	await expect(father).toHaveValue("");
	await relationship.selectOption({ label: "Anak" });
	await expect(father).toHaveValue(sutrisno.name);
	await passes(page, "a birth");

	await save(page);
	await expect(date).toBeFocused();
	await expect(page.getByText("Isian ini wajib diisi.")).toHaveCount(2);
	await date.fill("31022021");
	await date.press("Tab");
	await page.getByLabel("Jenis kelamin").selectOption({ label: "Perempuan" });
	await expect(page.getByText(/harus ada di kalender/)).toBeVisible();
	await date.fill("03022021");
	const name = `Rini ${tag()}`;
	await page.getByLabel("Nama", { exact: true }).fill(name);
	await page.getByLabel("Tempat lahir").fill("Sorek");
	await mother.fill("Siti Aminah");
	await expect(date).toHaveValue(EARLIER);
	// It lies before the first month of the recap.
	await expect(
		page.getByText(/^Rekap baru dimulai bulan .* Peristiwa ini dihitung di /),
	).toBeVisible();
	await save(page);

	await onFamilyPage(page, family.id);
	await expect(rowOf(page, name)).toContainText("Anak");
	await nothingStored(page);
	const child = (await readFamily(api, family.id)).members[3];
	expect(child).toMatchObject({
		name,
		sex: "female",
		birth_date: "2021-02-03",
		birth_place: "Sorek",
		father_name: sutrisno.name,
		mother_name: "Siti Aminah",
		citizenship: "wni",
	});
});

test("a family card that is full takes nobody more", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	await page.route(`**${getRecordBirthUrl()}`, (route) =>
		route.fulfill({
			status: 422,
			contentType: "application/problem+json",
			json: {
				type: "about:blank",
				title: "Validation failed",
				status: 422,
				code: "validation_failed",
				errors: [{ field: "members", code: "too_many_items" }],
			},
		}),
	);
	await page.goto(`${EVENTS}/kelahiran?keluarga=${family.id}`);
	await page.getByLabel("Tanggal lahir").fill(EARLIER);
	await page.getByLabel("Jenis kelamin").selectOption({ label: "Laki-laki" });
	await save(page);
	await expect(
		page.getByText("Satu kartu keluarga memuat paling banyak 40 orang."),
	).toBeVisible();
});

test("a save whose answer was lost is one birth", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const births = async () =>
		(await changesOf(api, family.id)).filter(({ kind }) => kind === "birth");
	const fill = async () => {
		await page.goto(`${EVENTS}/kelahiran?keluarga=${family.id}`);
		await page.getByLabel("Tanggal lahir").fill(EARLIER);
		await page.getByLabel("Jenis kelamin").selectOption({ label: "Laki-laki" });
	};
	const loseTheAnswer = () =>
		page.route(
			`**${getRecordBirthUrl()}`,
			async (route) => {
				await route.fetch();
				await route.abort();
			},
			{ times: 1 },
		);
	const lost = page
		.getByRole("alert")
		.filter({ hasText: "Koneksi terputus. Isian tetap ada, coba lagi." });

	await loseTheAnswer();
	await fill();
	await save(page);
	await expect(lost).toBeVisible();
	await save(page);
	await onFamilyPage(page, family.id);
	expect(await births()).toHaveLength(1);

	// What was changed after the lost answer is not recorded, and that is said.
	await loseTheAnswer();
	await fill();
	await save(page);
	await expect(lost).toBeVisible();
	await page.getByLabel("Tempat lahir").fill("Sorek");
	await save(page);
	await expect(page).toHaveURL(new RegExp(`${EVENTS}/[0-9a-f-]{36}$`));
	await expect(
		page.getByText(/Yang tercatat adalah isian sebelum Anda ubah/),
	).toBeVisible();
	expect(await births()).toHaveLength(2);
});

test("a second press after a save records nothing more", async ({ page }) => {
	const api = await arrange(page.request);
	const [rt, to] = [await anRt(api), await anRt(api)];
	const family = await aHousehold(api, rt.id);
	const kinds = async () =>
		(await changesOf(api, family.id)).map(({ kind }) => kind);
	const births = requestsTo(page, getRecordBirthUrl());
	await page.goto(`${EVENTS}/kelahiran?keluarga=${family.id}`);
	await page.getByLabel("Tanggal lahir").fill(EARLIER);
	await page.getByLabel("Jenis kelamin").selectOption({ label: "Laki-laki" });
	const { release } = await holdScreens(page);
	const button = page.getByRole("button", { name: "Simpan", exact: true });
	await pressTwice(page, button, page.getByText("Kelahiran dicatat."));
	const held = page.getByRole("button", { name: "Menyimpan…" });
	await expect(held).toBeDisabled();
	expect(births).toHaveLength(1);
	// It is saved, so leaving it loses nothing.
	await page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Rekap bulanan" })
		.click();
	await expect(
		page.getByRole("dialog", { name: "Perubahan belum disimpan" }),
	).toHaveCount(0);
	release();
	await expect(page).toHaveURL(/\/rekap$/);
	expect(await kinds()).toEqual(["birth", "arrival"]);

	// A dialog closes as soon as it is done.
	await record(page, family.id, "Pindah RT");
	const ask = page.getByRole("dialog", { name: "Pindah RT" });
	await ask.getByLabel("Tanggal pindah").fill(LATER);
	await ask.getByLabel("RT tujuan").selectOption(to.id);
	await pressTwice(
		page,
		ask.getByRole("button", { name: "Simpan" }),
		page.getByText("Pindah RT dicatat."),
	);
	await expect(ask).toHaveCount(0);
	expect(await kinds()).toEqual(["move", "birth", "arrival"]);
});

test("a form that somebody else made old is saved on the next press", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	await page.goto(`${EVENTS}/kelahiran?keluarga=${family.id}`);
	await page.getByLabel("Tanggal lahir").fill(LATER);
	await page.getByLabel("Jenis kelamin").selectOption({ label: "Laki-laki" });
	await leaves(api, family, [family.members[2]?.id ?? ""], "2021-02-03");
	await save(page);
	await expect(
		page.getByRole("alert").filter({
			hasText:
				"Data keluarga ini baru saja diubah orang lain. Periksa lagi, lalu tekan Simpan.",
		}),
	).toBeVisible();
	await expect(page.getByLabel("Tanggal lahir")).toHaveValue(LATER);
	await save(page);
	await onFamilyPage(page, family.id);
});

test("the death of the head asks who follows", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [sutrisno, wagiyem, budi] = family.members;
	// As once a month has been Sent.
	const months = await api.get<MonthLine[]>(getListMonthsUrl());
	await page.route(`**${getListMonthsUrl()}`, (route) =>
		route.fulfill({
			json: [
				...months,
				{ month: "2021-02-01", state: "sent", ended: true, can: [] },
			],
		}),
	);
	await record(page, family.id, "Kematian");
	const who = page.getByLabel("Siapa yang meninggal");
	const follows = page.getByLabel("Kepala keluarga yang baru");
	await who.selectOption({ label: wagiyem?.name });
	await expect(follows).toHaveCount(0);
	await who.selectOption({ label: sutrisno?.name });
	await expect(follows).toBeVisible();
	await expect(
		page.getByText(
			"Tempat ini ikut tercetak di data pribadi warga. Jangan tulis nama orang lain di sini.",
		),
	).toBeVisible();

	const date = page.getByLabel("Tanggal meninggal");
	await date.fill("01-01-1970");
	await page.getByLabel("Tempat meninggal").fill("RSUD Sorek");
	await save(page);
	await expect(follows).toHaveAttribute("aria-invalid", "true");
	await follows.selectOption({ label: wagiyem?.name });
	// Her son stays her son.
	await expect(page.getByLabel(`Hubungan ${budi?.name}`)).toHaveValue("child");
	await passes(page, "a death");
	await save(page);
	await expect(
		page.getByText("Tanggal ini sebelum tanggal lahir orangnya."),
	).toBeVisible();
	await date.fill(EARLIER);
	await expect(page.getByText(/sudah terkirim\. Peristiwa ini/)).toBeVisible();
	await save(page);

	await onFamilyPage(page, family.id);
	await expect(rowOf(page, sutrisno?.name ?? "")).toContainText("Meninggal");
	await expect(rowOf(page, wagiyem?.name ?? "")).toContainText(
		"Kepala Keluarga",
	);
	const [death] = await changesOf(api, family.id);
	expect(death).toMatchObject({
		kind: "death",
		happened_on: "2021-02-03",
		place: "RSUD Sorek",
	});
	await nothingStored(page);
});

test("two of three depart", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [sutrisno, wagiyem, budi] = family.members;
	await record(page, family.id, "Kepindahan");
	const box = (name = "") => page.getByRole("checkbox", { name });
	const follows = page.getByLabel("Kepala keluarga yang baru");
	const all = page.getByRole("checkbox", { name: "Seluruh keluarga" });
	await all.check();
	await expect(box(budi?.name)).toBeChecked();
	// Nobody is left to follow.
	await expect(follows).toHaveCount(0);
	await all.uncheck();
	await save(page);
	await expect(page.getByText("Pilih siapa yang pindah.")).toBeVisible();
	await box(sutrisno?.name).check();
	await box(wagiyem?.name).check();
	await expect(follows.getByRole("option")).toHaveText([
		"Pilih kepala keluarga",
		budi?.name ?? "",
	]);
	await follows.selectOption({ label: budi?.name });
	await page.getByLabel("Pindah ke").fill("Kota Sorek");
	// They came later than that, which the API knows.
	const date = page.getByLabel("Tanggal pindah");
	await date.fill("04-01-2020");
	await save(page);
	await expect(page.getByText(/lebih awal dari perubahan/)).toBeVisible();
	await expect(date).toBeFocused();
	const [arrival] = await changesOf(api, family.id);
	await expect(
		page.getByRole("link", { name: "Lihat catatan itu" }),
	).toHaveAttribute("href", `${EVENTS}/${arrival?.id}`);
	await date.fill(EARLIER);
	await passes(page, "a departure");
	await save(page);

	await onFamilyPage(page, family.id);
	await expect(rowOf(page, sutrisno?.name ?? "")).toContainText("Pindah");
	await expect(rowOf(page, wagiyem?.name ?? "")).toContainText("Pindah");
	await expect(rowOf(page, budi?.name ?? "")).toContainText("Kepala Keluarga");
});

test("someone who left comes back once the User knows them", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const nik = aNumber("020109");
	const [sutrisno, wagiyem, budi] = people();
	const family = await aHousehold(api, rt.id, [
		sutrisno,
		wagiyem,
		{ ...budi, nik, birth_place: "Sorek", mother_name: "Wagiyem" },
	]);
	const left = family.members[2];
	await leaves(api, family, [left?.id ?? ""], "2021-02-03");

	await record(page, family.id, "Kedatangan");
	const number = page.getByLabel("NIK anggota 1");
	await number.fill(nik);
	const row = page.getByRole("group", { name: "Anggota 1", exact: true });
	await expect(row).toBeVisible();
	const asked = page.getByText(/Orang yang sama\?/);
	await page.getByLabel("Nama anggota 1").fill(budi.name);
	await expect(asked).toContainText(budi.name);
	await expect(asked).toContainText("Lahir 02-01-2009");
	// Who was found is shown, and never a number.
	await expect(page.locator("body")).not.toContainText(nik);
	await passes(page, "an arrival");

	// It is not saved before the question is answered.
	await page.getByLabel("Hubungan anggota 1").selectOption({ label: "Anak" });
	await page.getByLabel("Tanggal datang").fill(LATER);
	await page.getByLabel("Datang dari").fill("Kota Sorek");
	await save(page);
	await expect(number).toBeFocused();
	await page.getByRole("button", { name: "Ya, orang yang sama" }).click();
	// What was recorded and not typed again would be lost.
	await expect(page.getByLabel("Tempat lahir anggota 1")).toHaveValue("Sorek");
	await expect(asked).toHaveCount(0);
	await save(page);

	await onFamilyPage(page, family.id);
	const back = await api.get<ResidentDetail>(getGetResidentUrl(left?.id ?? ""));
	expect(back.resident).toMatchObject({
		state: "active",
		birth_place: "Sorek",
		mother_name: "Wagiyem",
	});
	expect(back.events.map(({ kind }) => kind)).toEqual([
		"arrival",
		"departure",
		"arrival",
	]);
	await nothingStored(page);
});

test("a corrected NIK leaves nothing of the person it was", async ({
	page,
}) => {
	// Half a minute is too long for a test.
	await page.addInitScript(() => {
		const timeout = AbortSignal.timeout.bind(AbortSignal);
		AbortSignal.timeout = (ms) => timeout(Math.min(ms, 1500));
	});
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const [hisNik, herNik] = [aNumber("020109"), aNumber("450601")];
	const own = tag();
	const his = {
		name: `Budi ${own}`,
		birth_place: "Sorek",
		religion: "islam",
		mother_name: "Wagiyem",
		notes: "Dirawat neneknya",
	} as const;
	const hers = {
		name: `Rini ${own}`,
		birth_place: "Klaten",
		religion: "protestant",
		mother_name: "Siti",
		notes: "Menumpang",
	} as const;
	const family = await aHousehold(api, rt.id, [
		people()[0],
		{
			...his,
			nik: hisNik,
			sex: "male",
			relationship: "child",
			birth_date: "2009-01-02",
		},
		{
			...hers,
			nik: herNik,
			sex: "female",
			relationship: "child",
			birth_date: "2001-06-05",
		},
	]);
	const [, budi, rini] = family.members.map(({ id }) => id);
	await leaves(api, family, [budi ?? "", rini ?? ""], "2021-02-03");

	await page.goto(`${EVENTS}/kedatangan?keluarga=${family.id}`);
	await page.getByText("Dapat membaca dan keterangan").click();
	const field = (label: string) => page.getByLabel(`${label} anggota 1`);
	const number = field("NIK");
	const yes = page.getByRole("button", { name: "Ya, orang yang sama" });
	const again = (name: string) =>
		page.getByText(`Data ${name} yang dulu dipakai lagi.`);
	const holds = async (person: typeof his | typeof hers | null) => {
		await expect(field("Nama")).toHaveValue(person?.name ?? "");
		await expect(field("Tempat lahir")).toHaveValue(person?.birth_place ?? "");
		await expect(field("Agama")).toHaveValue(person?.religion ?? "");
		await expect(field("Ibu")).toHaveValue(person?.mother_name ?? "");
		await expect(field("Keterangan")).toHaveValue(person?.notes ?? "");
	};

	// Neither a new person nor the next one gets what was his.
	await number.fill(hisNik);
	await number.press("Tab");
	await yes.click();
	await holds(his);
	await number.fill(aNumber("020109"));
	await holds(null);
	await number.fill(hisNik);
	await yes.click();
	await holds(his);
	await number.fill(herNik);
	await number.press("Tab");
	await holds(null);
	await expect(field("Tanggal lahir")).toHaveValue("05-06-2001");
	await expect(field("L/P")).toHaveValue("female");

	// Nor does it stay when the User takes the answer back.
	await number.fill(hisNik);
	await yes.click();
	await expect(again(his.name)).toBeVisible();
	await holds(his);
	await passes(page, "someone who is back");
	await page.getByRole("button", { name: "Bukan orang ini" }).click();
	await expect(number).toBeFocused();
	await holds(null);

	// No answer comes: it gives up, and says so.
	const hisData = `**${getGetResidentUrl(budi ?? "")}`;
	const release = await hold(page, hisData);
	await yes.click();
	await expect(
		page.getByRole("button", { name: "Mengambil datanya…" }),
	).toBeDisabled();
	await expect(page.getByText("Koneksi terputus. Coba lagi.")).toBeVisible();
	await expect(yes).toBeEnabled();
	await holds(null);
	// The answer comes once another NIK stands there.
	await yes.click();
	await number.fill(herNik);
	release();
	await number.press("Tab");
	await expect(yes).toBeEnabled();
	await holds(null);

	await yes.click();
	await expect(again(hers.name)).toBeVisible();
	await field("Hubungan").selectOption({ label: "Anak" });
	await page.getByLabel("Tanggal datang").fill(LATER);
	await save(page);
	await onFamilyPage(page, family.id);
	const residents = await Promise.all(
		[budi, rini].map((id = "") =>
			api.get<ResidentDetail>(getGetResidentUrl(id)),
		),
	);
	expect(residents.map(({ resident }) => resident)).toMatchObject([
		{ ...his, state: "left" },
		{ ...hers, state: "active" },
	]);
	await nothingStored(page);
});

test("what is recorded of someone who is back wins over their NIK", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	// It says a boy of 02-01-2009, and she is neither.
	const nik = aNumber("020109");
	const rini: Someone = {
		name: `Rini ${tag()}`,
		nik,
		sex: "female",
		relationship: "child",
		birth_date: "2009-03-04",
	};
	const family = await aHousehold(api, rt.id, [people()[0], rini]);
	const id = family.members[1]?.id ?? "";
	await leaves(api, family, [id], "2021-02-03");

	await page.goto(`${EVENTS}/kedatangan?keluarga=${family.id}`);
	const field = (label: string) => page.getByLabel(`${label} anggota 1`);
	const [number, born, sex] = [
		field("NIK"),
		field("Tanggal lahir"),
		field("L/P"),
	];
	const yes = page.getByRole("button", { name: "Ya, orang yang sama" });
	const row = page.getByRole("group", { name: "Anggota 1", exact: true });
	const said = page.getByRole("listitem").filter({ has: row });
	await number.fill(nik);
	await number.press("Tab");
	await expect(born).toHaveValue("02-01-2009");
	await expect(sex).toHaveValue("male");

	// What came from the NIK goes with it.
	await number.fill("");
	await number.press("Tab");
	await expect(born).toHaveValue("");
	await expect(sex).toHaveValue("");

	// A late answer leaves the User in the field they went on to.
	await number.fill(nik);
	await number.press("Tab");
	const release = await hold(page, `**${getGetResidentUrl(id)}`);
	await yes.click();
	await field("Agama").focus();
	release();
	await expect(born).toHaveValue("04-03-2009");
	await expect(sex).toHaveValue("female");
	await expect(field("Agama")).toBeFocused();
	await expect(said).toContainText("Tidak cocok dengan NIK");
	await expect(said).not.toContainText("Di data lama");

	// What the User types stands, beside what is recorded.
	await born.fill("05-03-2009");
	await expect(said).toContainText("Di data lama: 04-03-2009.");
	await passes(page, "a birth date other than the recorded one");
	await born.fill("04-03-2009");
	await expect(said).not.toContainText("Di data lama");

	await field("Hubungan").selectOption({ label: "Anak" });
	await page.getByLabel("Tanggal datang").fill(LATER);
	await save(page);
	await onFamilyPage(page, family.id);
	const { resident } = await api.get<ResidentDetail>(getGetResidentUrl(id));
	expect(resident).toMatchObject({
		state: "active",
		sex: "female",
		birth_date: "2009-03-04",
	});
});

test("a form where everything is as it was is left without a question", async ({
	page,
}) => {
	await page.goto(`${EVENTS}/kedatangan`);
	const citizenship = page.getByLabel("Kewarganegaraan anggota 1");
	await citizenship.selectOption("wna");
	await citizenship.selectOption("wni");
	await page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Peristiwa" })
		.click();
	await expect(page).toHaveURL(new RegExp(`${EVENTS}$`));
});

test("who is recorded as dead does not arrive", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const nik = aNumber("020109");
	const [sutrisno, wagiyem, budi] = people();
	const family = await aHousehold(api, rt.id, [
		sutrisno,
		wagiyem,
		{ ...budi, nik },
	]);
	await api.post(getRecordDeathUrl(), {
		header: header("2021-02-03"),
		resident: family.members[2]?.id,
		updated_at: family.updated_at,
	});
	await page.goto(`${EVENTS}/kedatangan?keluarga=${family.id}`);
	await page.getByLabel("NIK anggota 1").fill(nik);
	await page.getByLabel("Nama anggota 1").fill(budi.name);
	await expect(
		page.getByText(/tercatat meninggal.*batalkan dulu catatan kematiannya/),
	).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Ya, orang yang sama" }),
	).toHaveCount(0);
});

test("a whole new Family arrives from the screen of events", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const card = aNumber();
	await page.goto(EVENTS);
	await page.getByRole("button", { name: "Catat perubahan" }).click();
	await page.getByRole("menuitem", { name: "Kedatangan" }).click();
	await page.getByLabel("Tanggal datang").fill(EARLIER);
	await page.getByRole("checkbox", { name: "Koreksi pencatatan" }).check();
	await page.getByLabel("Nomor KK").fill(card);
	await page
		.getByLabel("RT", { exact: true })
		.selectOption({ label: rt.label });
	const own = tag();
	const fill = async (n: number, sex: string, relationship?: string) => {
		await page.getByLabel(`Nama anggota ${n}`).fill(`Karto ${n} ${own}`);
		await page.getByLabel(`L/P anggota ${n}`).selectOption({ label: sex });
		await page.getByLabel(`Tanggal lahir anggota ${n}`).fill("12-03-1980");
		if (relationship) {
			await page
				.getByLabel(`Hubungan anggota ${n}`)
				.selectOption({ label: relationship });
		}
	};
	await fill(1, "L");
	await page.getByRole("button", { name: "Tambah anggota" }).click();
	await fill(2, "P", "Istri");
	await passes(page, "the arrival of a Family");
	await save(page);

	await expect(
		page.getByRole("heading", { level: 1, name: `Keluarga Karto 1 ${own}` }),
	).toBeVisible();
	await expect(rowOf(page, `Karto 2 ${own}`)).toContainText("Istri");
	const history = page.getByRole("region", { name: "Catatan perubahan" });
	await expect(history).toContainText("Kedatangan");
	await expect(history).toContainText("Koreksi pencatatan");
	await nothingStored(page);
});

test("a card number that nobody uses any more is used again", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const card_number = aNumber();
	const [, , budi] = people();
	const alone: Someone = { ...budi, relationship: "head" };
	const family = await aHousehold(api, rt.id, [alone], { card_number });
	await leaves(api, family, [family.members[0]?.id ?? ""], "2021-02-03");
	await page.goto(`${FAMILIES}/${family.id}`);
	await expect(
		page.getByText("Tidak ada lagi yang tinggal di keluarga ini."),
	).toBeVisible();

	await page.goto(`${EVENTS}/kedatangan`);
	await page.getByLabel("Nomor KK").fill(card_number);
	await page.getByLabel("Tanggal datang").fill(LATER);
	await expect(
		page.getByText(
			"Nomor KK ini milik keluarga yang sudah kosong. Keluarga itu dipakai lagi.",
		),
	).toBeVisible();
	await page
		.getByLabel("RT", { exact: true })
		.selectOption({ label: rt.label });
	const name = `Karto ${tag()}`;
	await page.getByLabel("Nama anggota 1").fill(name);
	await page.getByLabel("L/P anggota 1").selectOption({ label: "L" });
	await page.getByLabel("Tanggal lahir anggota 1").fill("12-03-1980");
	await save(page);
	await onFamilyPage(page, family.id);
	await expect(rowOf(page, name)).toContainText("Kepala Keluarga");
});

test("three Families move to another RT at once", async ({ page }) => {
	const api = await arrange(page.request);
	const [from, to] = [await anRt(api), await anRt(api)];
	const own = tag();
	const named = (n: number, rtId: string) =>
		aHousehold(api, rtId, [
			{ ...people()[0], name: `Karto ${n} ${own}` },
			people()[1],
		]);
	const families = [];
	for (const n of [1, 2, 3]) families.push(await named(n, from.id));
	// Somebody ticked one that is there already.
	await named(4, to.id);

	await page.goto(FAMILIES);
	await page.getByRole("searchbox").fill(own);
	await expect(page.getByText("4 keluarga", { exact: true })).toBeVisible();
	const one = page.getByRole("checkbox", { name: `Pilih Karto 1 ${own}` });
	await one.check();
	await expect(page.getByText("1 keluarga dipilih")).toBeVisible();
	await page
		.getByRole("checkbox", { name: "Pilih semua di halaman ini" })
		.check();
	await expect(page.getByText("4 keluarga dipilih")).toBeVisible();
	await passes(page, "Families chosen in the list");
	await page.getByRole("button", { name: "Pindah RT" }).click();
	const ask = page.getByRole("dialog", { name: "Pindah RT" });
	await expect(ask.getByText(FINAL)).toBeVisible();
	// An address is one Family's.
	await expect(ask.getByLabel("Tanggal pindah")).toBeVisible();
	await expect(ask.getByLabel(/^Alamat baru/)).toHaveCount(0);
	const target = ask.getByLabel("RT tujuan");
	await target.selectOption(to.id);
	await ask.getByLabel("Tanggal pindah").fill(EARLIER);
	await expect(ask.getByText(/^Rekap baru .* Perubahan ini/)).toBeVisible();
	await save(page);
	await expect(target).toBeFocused();
	await expect(target).toHaveAttribute("aria-invalid", "true");
	await passes(page, "a move");
	await ask.getByRole("button", { name: `Lepaskan Karto 4 ${own}` }).click();
	await save(page);

	await expect(ask).toHaveCount(0);
	await expect(page.getByText(/keluarga dipilih/)).toHaveCount(0);
	for (const { id, updated_at } of families) {
		const now = await readFamily(api, id);
		expect(now.place.rt_id).toBe(to.id);
		expect(now.updated_at).not.toBe(updated_at);
	}
	// One change for all of them.
	const [move] = await changesOf(api, families[0]?.id ?? "");
	expect(move).toMatchObject({ kind: "move", happened_on: "2021-02-03" });
	expect(move?.families).toHaveLength(3);
	await nothingStored(page);
});

test("one Family moves from its page, with a new address", async ({ page }) => {
	const api = await arrange(page.request);
	const [from, to] = [await anRt(api), await anRt(api)];
	const family = await aHousehold(api, from.id);
	await record(page, family.id, "Pindah RT");
	const ask = page.getByRole("dialog", { name: "Pindah RT" });
	const date = ask.getByLabel("Tanggal pindah");
	await date.fill(EARLIER);
	// The way out asks, and what was typed stays.
	await page.keyboard.press("Escape");
	await page
		.getByRole("dialog", { name: "Perubahan belum disimpan" })
		.getByRole("button", { name: "Tetap di sini" })
		.click();
	await expect(date).toHaveValue(EARLIER);
	await ask.getByLabel("RT tujuan").selectOption(to.id);
	await ask.getByLabel(/^Alamat baru/).fill("Jl. Kenanga 7");
	await save(page);
	await expect(ask).toHaveCount(0);
	const main = page.getByRole("main");
	await expect(main.getByText("Jl. Kenanga 7")).toBeVisible();
	await expect(
		page.getByRole("region", { name: "Catatan perubahan" }),
	).toContainText("Pindah RT");
	expect((await readFamily(api, family.id)).place.rt_id).toBe(to.id);
});

test("two people of two Families marry", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const own = tag();
	const his = await aHousehold(api, rt.id);
	const hers = await aHousehold(api, rt.id, [
		{ ...people()[0], name: `Karto ${own}` },
		{
			name: `Rini ${own}`,
			sex: "female",
			relationship: "child",
			birth_date: "2001-05-06",
		},
	]);
	const [budi, rini] = [his.members[2]?.name, hers.members[1]?.name];
	await record(page, his.id, "Pisah atau gabung keluarga");
	await expect(
		page.getByRole("heading", { level: 1, name: "Pisah atau gabung keluarga" }),
	).toBeVisible();
	await page.getByRole("checkbox", { name: budi }).check();
	await page.getByRole("button", { name: "Tambah dari keluarga lain" }).click();
	await page.getByLabel("Cari keluarga lain").fill(own);
	await page.getByRole("button", { name: `Karto ${own}` }).click();
	await page.getByRole("checkbox", { name: rini }).check();
	const card = aNumber();
	await page.getByLabel("Nomor KK").fill(card);
	await page
		.getByLabel("RT", { exact: true })
		.selectOption({ label: rt.label });
	await page.getByLabel("Tanggal perubahan").fill(EARLIER);
	await page.getByLabel(`Hubungan ${budi}`).selectOption({ label: "Anak" });
	await page.getByLabel(`Hubungan ${rini}`).selectOption({ label: "Istri" });
	await save(page);
	await expect(
		page.getByText("Keluarga harus punya satu Kepala Keluarga."),
	).toBeVisible();
	await page
		.getByLabel(`Hubungan ${budi}`)
		.selectOption({ label: "Kepala Keluarga" });
	await passes(page, "a marriage");
	await save(page);

	await expect(
		page.getByRole("heading", { level: 1, name: `Keluarga ${budi}` }),
	).toBeVisible();
	await expect(rowOf(page, rini ?? "")).toContainText("Istri");
	await expect(
		page.getByRole("region", { name: "Catatan perubahan" }),
	).toContainText("Pindah keluarga");
	expect((await readFamily(api, his.id)).members).toHaveLength(2);
	expect((await readFamily(api, hers.id)).members).toHaveLength(1);
	await nothingStored(page);
});

test("a refused split names whose NIK stands in the wrong place", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const nik = aNumber("020109");
	const [sutrisno, wagiyem, budi] = people();
	const family = await aHousehold(api, rt.id, [
		sutrisno,
		wagiyem,
		{ ...budi, nik },
	]);
	const [, , his] = family.members;
	await page.goto(`${EVENTS}/pisah?keluarga=${family.id}&warga=${his?.id}`);
	// The number of a person where the family card's belongs.
	await page.getByLabel("Nomor KK").fill(nik);
	await page
		.getByLabel("RT", { exact: true })
		.selectOption({ label: rt.label });
	await page.getByLabel("Tanggal perubahan").fill(EARLIER);
	await page
		.getByLabel(`Hubungan ${budi.name}`)
		.selectOption({ label: "Kepala Keluarga" });
	await save(page);
	await expect(page.getByRole("alert")).toHaveText(
		`Belum tersimpan. NIK ${budi.name}: Ini nomor KK, bukan NIK.`,
	);
});

test("a Family that somebody emptied meanwhile is named and let go", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const [from, to] = [await anRt(api), await anRt(api)];
	const own = tag();
	const alone = (name: string) =>
		aHousehold(api, from.id, [{ ...people()[0], name: `${name} ${own}` }]);
	const [stays, goes] = [await alone("Karto"), await alone("Budi")];
	await page.goto(FAMILIES);
	await page.getByRole("searchbox").fill(own);
	await expect(page.getByText("2 keluarga", { exact: true })).toBeVisible();
	await page
		.getByRole("checkbox", { name: "Pilih semua di halaman ini" })
		.check();
	await leaves(api, goes, [goes.members[0]?.id ?? ""], "2021-02-03");
	await page.getByRole("button", { name: "Pindah RT" }).click();
	const ask = page.getByRole("dialog", { name: "Pindah RT" });
	const row = ask.getByRole("listitem").filter({ hasText: `Budi ${own}` });
	await expect(row).toContainText("Tidak ada lagi yang tinggal di sini");
	await ask.getByLabel("RT tujuan").selectOption(to.id);
	await ask.getByLabel("Tanggal pindah").fill(LATER);
	await save(page);
	const release = row.getByRole("button", { name: `Lepaskan Budi ${own}` });
	await expect(release).toBeFocused();
	await expect(ask.getByRole("alert")).toContainText("Belum tersimpan.");
	await release.click();
	await save(page);
	await expect(ask).toHaveCount(0);
	expect((await readFamily(api, stays.id)).place.rt_id).toBe(to.id);
});

test("a head who leaves for the card of an emptied Family is followed", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const card_number = aNumber();
	const [sutrisno, wagiyem, budi] = people();
	const alone: Someone = { ...budi, relationship: "head" };
	const emptied = await aHousehold(api, rt.id, [alone], { card_number });
	await leaves(api, emptied, [emptied.members[0]?.id ?? ""], "2021-02-03");
	const family = await aHousehold(api, rt.id, [sutrisno, wagiyem]);

	await page.goto(
		`${EVENTS}/pisah?keluarga=${family.id}&warga=${family.members[0]?.id}`,
	);
	await expect(
		page.getByRole("checkbox", { name: sutrisno.name }),
	).toBeChecked();
	const number = page.getByLabel("Nomor KK");
	await number.fill(card_number);
	await number.press("Tab");
	await page.getByRole("button", { name: "Pakai keluarga itu" }).click();
	await expect(number).toHaveCount(0);
	await page.getByLabel("Tanggal perubahan").fill(LATER);
	await page
		.getByLabel(`Hubungan ${sutrisno.name}`)
		.selectOption({ label: "Kepala Keluarga" });
	const follows = page.getByLabel("Kepala keluarga yang baru");
	await save(page);
	await expect(follows).toBeFocused();
	await follows.selectOption({ label: wagiyem.name });
	await save(page);

	await onFamilyPage(page, emptied.id);
	await expect(rowOf(page, sutrisno.name)).toContainText("Kepala Keluarga");
	const [stays] = (await readFamily(api, family.id)).members;
	expect(stays).toMatchObject({ name: wagiyem.name, relationship: "head" });
});

test("a half-filled form asks before it is left", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const away = page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Penduduk", exact: true });
	const ask = page.getByRole("dialog", { name: "Perubahan belum disimpan" });
	for (const [form, label] of [
		["kelahiran", "Tanggal lahir"],
		["kematian", "Tanggal meninggal"],
		["kedatangan", "Tanggal datang"],
		["kepindahan", "Tanggal pindah"],
		["pisah", "Tanggal perubahan"],
	] as const) {
		await page.goto(`${EVENTS}/${form}?keluarga=${family.id}`);
		// Untouched, it is left without a question.
		await expect(page.getByLabel(label)).toBeVisible();
		await away.click();
		await expect(page).toHaveURL(new RegExp(`${PEOPLE}$`));
		await page.goto(`${EVENTS}/${form}?keluarga=${family.id}`);
		await page.getByLabel(label).fill(EARLIER);
		await away.click();
		await ask.getByRole("button", { name: "Tetap di sini" }).click();
		await expect(page.getByLabel(label)).toHaveValue(EARLIER);
		await away.click();
		await ask.getByRole("button", { name: "Tinggalkan" }).click();
		await expect(page).toHaveURL(new RegExp(`${PEOPLE}$`));
	}
});

test("the Family of an event is found first when none was chosen", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	await page.goto(`${EVENTS}/kepindahan`);
	await page.getByLabel("Cari keluarganya").fill(family.members[2]?.name ?? "");
	await passes(page, "the choice of a Family");
	await page.getByRole("button", { name: family.members[0]?.name }).click();
	await expect(page).toHaveURL(new RegExp(`\\?keluarga=${family.id}$`));
	await expect(
		page.getByRole("checkbox", { name: family.members[2]?.name }),
	).toBeVisible();
	// A name has no place in an address.
	await page.goto(`${EVENTS}/kepindahan?keluarga=Sutrisno`);
	await expect(page.getByLabel("Cari keluarganya")).toBeVisible();
});

test("after the lock a Family is corrected, and grows by events only", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [, wagiyem, budi] = family.members;
	await leaves(api, family, [budi?.id ?? ""], "2021-02-03");
	await page.goto(`${FAMILIES}/${family.id}`);
	await expect(
		page.getByRole("button", { name: "Hapus keluarga" }),
	).toHaveCount(0);
	await page.getByRole("link", { name: "Ubah" }).click();
	const name = page.getByLabel("Nama anggota 2");
	await expect(name).toHaveValue(wagiyem?.name ?? "");
	await expect(
		page.getByRole("button", { name: "Tambah anggota" }),
	).toHaveCount(0);
	await expect(page.getByRole("button", { name: /^Hapus/ })).toHaveCount(0);
	await expect(page.getByLabel("RT", { exact: true })).toHaveCount(0);
	await expect(page.getByLabel("Jumlah anggota")).toHaveCount(0);
	await expect(page.getByText("Sudah pindah")).toBeVisible();
	await expect(
		page.getByText(/anggota bertambah atau berkurang lewat peristiwa/),
	).toBeVisible();
	await passes(page, "a correction after the lock");
	await name.fill(`${wagiyem?.name} Lestari`);
	await save(page);
	await onFamilyPage(page, family.id);
	await expect(rowOf(page, `${wagiyem?.name} Lestari`)).toBeVisible();
});

/** "Batalkan catatan" on the page of a change, with a reason filled in. */
async function startVoid(page: Page, reason: string): Promise<Locator> {
	await page.getByRole("button", { name: "Batalkan catatan" }).click();
	const ask = page.getByRole("dialog", { name: "Batalkan catatan ini?" });
	await ask.getByLabel("Alasan").fill(reason);
	return ask;
}

const pressVoid = (ask: Locator) =>
	ask.getByRole("button", { name: "Batalkan catatan" }).click();

test("a void that is refused leads to the newer change", async ({
	page,
	context,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [arrival] = await changesOf(api, family.id);
	const budi = family.members[2];
	const left = await leaves(api, family, [budi?.id ?? ""], "2021-02-03");

	await page.goto(`${EVENTS}/${arrival?.id}`);
	await page.getByRole("button", { name: "Batalkan catatan" }).click();
	const ask = page.getByRole("dialog", { name: "Batalkan catatan ini?" });
	const reason = ask.getByLabel("Alasan");
	await pressVoid(ask);
	await expect(reason).toBeFocused();
	await expect(ask.getByText("Isian ini wajib diisi.")).toBeVisible();
	await reason.fill("Salah catat");
	// The way out asks, and what was typed stays.
	await page.keyboard.press("Escape");
	await page
		.getByRole("dialog", { name: "Perubahan belum disimpan" })
		.getByRole("button", { name: "Tetap di sini" })
		.click();
	await expect(reason).toHaveValue("Salah catat");
	await pressVoid(ask);
	await expect(ask.getByRole("alert")).toContainText(
		"Batalkan dulu yang lebih baru.",
	);
	await passes(page, "a refused void");

	// The newer one goes first, beside this one.
	const opened = context.waitForEvent("page");
	await ask.getByRole("link", { name: "Lihat catatan itu" }).click();
	const newer = await opened;
	await expect(newer).toHaveURL(new RegExp(`${EVENTS}/${left.id}$`));
	await pressVoid(await startVoid(newer, "Tidak jadi pindah"));
	const said = newer.getByRole("main");
	await expect(said.getByText("Dibatalkan", { exact: true })).toBeVisible();
	await expect(said.getByText("Tidak jadi pindah")).toBeVisible();
	// He lives here again, whatever the change made of him.
	const him = said.getByRole("region", { name: "Orang" });
	await expect(him).toContainText(budi?.name ?? "");
	await expect(him).not.toContainText("Pindah");
	await expect(
		newer.getByRole("button", { name: "Batalkan catatan" }),
	).toHaveCount(0);
	await passes(newer, "a voided change");
	await nothingStored(newer);
	await newer.close();
	expect((await readFamily(api, family.id)).members[2]?.state).toBe("active");

	await pressVoid(ask);
	await expect(ask).toHaveCount(0);
	await expect(page.getByText("Catatan dibatalkan.")).toBeVisible();
	// Whoever came with it was never here: a name, and nowhere to go.
	const everyone = page.getByRole("region", { name: "Orang" });
	await expect(everyone).toContainText(budi?.name ?? "");
	await expect(everyone.getByRole("link")).toHaveCount(0);
	await page.goto(`${FAMILIES}/${family.id}`);
	await expect(
		page.getByText(/kosong karena catatan yang membuatnya dibatalkan/),
	).toBeVisible();
	await passes(page, "a Family of a voided change");
	await nothingStored(page);
});

test("a void asks who is the head when nobody would be", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [sutrisno, wagiyem, budi] = family.members;
	const first = await leaves(api, family, [budi?.id ?? ""], "2021-02-03");
	const rest = await leaves(
		api,
		await readFamily(api, family.id),
		[sutrisno?.id ?? "", wagiyem?.id ?? ""],
		"2021-03-04",
	);
	const relationship = (ask: Locator, name?: string) =>
		ask.getByLabel(`Hubungan ${name}`);

	// He comes back to nobody.
	await page.goto(`${EVENTS}/${first.id}`);
	let ask = await startVoid(page, "Tidak jadi pindah");
	await pressVoid(ask);
	const his = relationship(ask, budi?.name);
	await expect(his).toBeFocused();
	await expect(his).toHaveValue("");
	await his.selectOption({ label: "Anak" });
	await pressVoid(ask);
	await expect(
		ask.getByText("Keluarga harus punya satu Kepala Keluarga."),
	).toBeVisible();
	await his.selectOption({ label: "Kepala Keluarga" });
	await pressVoid(ask);
	await expect(ask).toHaveCount(0);
	expect((await readFamily(api, family.id)).members[2]).toMatchObject({
		state: "active",
		relationship: "head",
	});

	// And his parents to him, whom their change does not name.
	await page.goto(`${EVENTS}/${rest.id}`);
	ask = await startVoid(page, "Tidak jadi pindah");
	await pressVoid(ask);
	await expect(relationship(ask, sutrisno?.name)).toBeFocused();
	await passes(page, "a void that asks for relationships");
	for (const [name, label] of [
		[sutrisno?.name, "Kepala Keluarga"],
		[wagiyem?.name, "Istri"],
		[budi?.name, "Anak"],
	] as const) {
		await relationship(ask, name).selectOption({ label });
	}
	await pressVoid(ask);
	await expect(ask).toHaveCount(0);
	const { members } = await readFamily(api, family.id);
	expect(
		members.map(({ state, relationship }) => [state, relationship]),
	).toEqual([
		["active", "head"],
		["active", "wife"],
		["active", "child"],
	]);
	await nothingStored(page);
});

test("a void whose answer was lost is done on the next press", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const left = await leaves(
		api,
		family,
		[family.members[2]?.id ?? ""],
		"2021-02-03",
	);
	await page.route(
		`**${getVoidChangeUrl(left.id)}`,
		async (route) => {
			await route.fetch();
			await route.abort();
		},
		{ times: 1 },
	);
	await page.goto(`${EVENTS}/${left.id}`);
	const ask = await startVoid(page, " Tidak jadi pindah ");
	await pressVoid(ask);
	await expect(ask.getByRole("alert")).toContainText("Koneksi terputus");
	await pressVoid(ask);
	await expect(ask).toHaveCount(0);
	await expect(page.getByText("Catatan dibatalkan.")).toBeVisible();
});

test("a void that is done is not sent again while its dialog closes", async ({
	page,
	context,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [arrival] = await changesOf(api, family.id);
	const sent = requestsTo(page, getVoidChangeUrl(arrival?.id ?? ""));
	await page.goto(`${EVENTS}/${arrival?.id}`);
	const ask = await startVoid(page, "Salah catat");
	const animations = await context.newCDPSession(page);
	await animations.send("Animation.enable");
	await animations.send("Animation.setPlaybackRate", { playbackRate: 0.02 });
	await pressTwice(
		page,
		ask.getByRole("button", { name: "Batalkan catatan" }),
		page.getByText("Catatan dibatalkan."),
	);
	await animations.send("Animation.setPlaybackRate", { playbackRate: 1 });
	await expect(ask).toHaveCount(0);
	expect(sent).toHaveLength(1);
});

test("a void that asks about people who are gone says so", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [arrival] = await changesOf(api, family.id);
	// As when somebody else moves them before the Family is read.
	await page.route(`**${getVoidChangeUrl(arrival?.id ?? "")}`, (route) =>
		route.fulfill({
			status: 409,
			contentType: "application/problem+json",
			json: {
				type: "about:blank",
				title: "Conflict",
				status: 409,
				code: "relationships_needed",
				about: { resident_ids: [randomUUID()], family_ids: [family.id] },
			},
		}),
	);
	await page.goto(`${EVENTS}/${arrival?.id}`);
	const ask = await startVoid(page, "Salah catat");
	await pressVoid(ask);
	await expect(ask.getByRole("alert")).toHaveText(
		"Susunan keluarganya baru saja berubah. Buka lagi halaman ini, lalu coba lagi.",
	);
	await expect(ask.getByLabel(/^Hubungan/)).toHaveCount(0);
});

test("a void that leads back to a closed RT says so", async ({ page }) => {
	const api = await arrange(page.request);
	const [from, to] = [await anRt(api), await anRt(api)];
	const { id, updated_at } = await aHousehold(api, from.id);
	const move = await api.post<ChangeDetail>(getMoveFamiliesUrl(), {
		header: header("2021-02-03"),
		families: [{ family: id, updated_at }],
		rt_id: to.id,
		address: null,
	});
	await api.post(getDeactivateRegionUnitUrl(from.id));
	await page.goto(`${EVENTS}/${move.id}`);
	const ask = await startVoid(page, "Salah catat");
	await pressVoid(ask);
	await expect(ask.getByRole("alert")).toHaveText("RT ini nonaktif.");
	await expect(ask.getByLabel("Alasan")).toHaveValue("Salah catat");
	expect((await readFamily(api, id)).place.rt_id).toBe(to.id);
});

test("a change that somebody else voided first is not voided again", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [arrival] = await changesOf(api, family.id);
	await page.goto(`${EVENTS}/${arrival?.id}`);
	const ask = await startVoid(page, "Salah catat");
	await api.post(getVoidChangeUrl(arrival?.id ?? ""), {
		reason: "Tercatat dua kali",
	});
	await pressVoid(ask);
	await expect(ask.getByRole("alert")).toHaveText(
		"Catatan ini sudah dibatalkan.",
	);
	// The page behind it says why.
	await ask.getByRole("button", { name: "Tutup" }).first().click();
	await page
		.getByRole("dialog", { name: "Perubahan belum disimpan" })
		.getByRole("button", { name: "Tinggalkan" })
		.click();
	await expect(ask).toHaveCount(0);
	const main = page.getByRole("main");
	await expect(main.getByText("Tercatat dua kali")).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Batalkan catatan" }),
	).toHaveCount(0);
});

test("a void that would fill a family card too far says so", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	const [arrival] = await changesOf(api, family.id);
	// Forty people are many to record; the API's own answer is tested there.
	await page.route(`**${getVoidChangeUrl(arrival?.id ?? "")}`, (route) =>
		route.fulfill({
			status: 422,
			contentType: "application/problem+json",
			body: JSON.stringify({
				type: "about:blank",
				title: "Unprocessable Entity",
				status: 422,
				code: "validation_failed",
				errors: [{ field: "members", code: "too_many_items" }],
			}),
		}),
	);
	await page.goto(`${EVENTS}/${arrival?.id}`);
	const ask = await startVoid(page, "Salah catat");
	await pressVoid(ask);
	await expect(ask.getByRole("alert")).toHaveText(
		"Satu kartu keluarga memuat paling banyak 40 orang.",
	);
});

test("a User who may only read is not offered to record", async ({ page }) => {
	const api = await arrange(page.request);
	const rt = await anRt(api);
	const family = await aHousehold(api, rt.id);
	await onlyReading(page);
	await page.goto(EVENTS);
	await expect(page.getByRole("table")).toBeVisible();
	await expect(page.getByText(/Pindah RT dicatat dari/)).toHaveCount(0);
	for (const path of [
		EVENTS,
		`${FAMILIES}/${family.id}`,
		`${PEOPLE}/${family.members[0]?.id}`,
	]) {
		await page.goto(path);
		await expect(page.locator('[data-slot="skeleton"]')).toHaveCount(0);
		await expect(
			page.getByRole("button", { name: "Catat perubahan" }),
		).toHaveCount(0);
		await expect(page.getByRole("link", { name: "Ubah" })).toHaveCount(0);
	}
	const [arrival] = await changesOf(api, family.id);
	await page.goto(`${EVENTS}/${arrival?.id}`);
	await expect(page.getByRole("region", { name: "Orang" })).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Batalkan catatan" }),
	).toHaveCount(0);
	await page.goto(FAMILIES);
	await expect(page.getByRole("table")).toBeVisible();
	await expect(
		page.getByRole("main").getByRole("checkbox", { name: /^Pilih/ }),
	).toHaveCount(0);
});
