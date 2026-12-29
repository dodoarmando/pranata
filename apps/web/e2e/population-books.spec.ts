import { randomUUID } from "node:crypto";
import { expect, type Page, type Route, test } from "@playwright/test";
import { visibleNav } from "../src/admin/nav";
import type {
	Dashboard,
	MonthDetail,
	MonthLine,
	PopulationStatus,
	Signers,
	StayDetail,
	StayInput,
	StayNumber,
	StayPage,
} from "../src/api/generated/model";
import {
	getCloseMonthUrl,
	getCreateStayUrl,
	getEndStayUrl,
	getGetMonthUrl,
	getGetPopulationStatusUrl,
	getGetSignersUrl,
	getGetStayUrl,
	getListMonthsUrl,
	getListStaysUrl,
	getPrintMutationsUrl,
	getPrintRecapUrl,
	getReopenMonthUrl,
	getRevealStayUrl,
	getSearchFamiliesUrl,
	getSearchResidentsUrl,
	getSendMonthUrl,
	getUpdateStayUrl,
	getVoidStayUrl,
} from "../src/api/generated/population/population";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	type Api,
	arrange,
	sessionFile,
	tag,
} from "./helpers/arrange";
import { onlyReading, passes, printed, requireSudoOnce } from "./helpers/pages";

// The months of the recap (D-82) and the Temporary Stays (D-83), after
// population-locked.spec.ts has locked the Baseline for good. A month has to end
// before it can be closed, so what follows on that has fixed answers here; the
// API's own tests cover what they stand for.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

const MONTHS = "/admin/kependudukan/rekap";

test.beforeEach(async ({ page }) => {
	const api = await arrange(page.request);
	const status = await api.get<PopulationStatus>(getGetPopulationStatusUrl());
	expect(status.locked, "population-locked ran before").toBe(true);
});

/** The newest month, which is the one that is still going on. */
async function thisMonth(api: Api): Promise<MonthLine> {
	const [newest] = await api.get<MonthLine[]>(getListMonthsUrl());
	if (!newest) throw new Error("the first month is the next one");
	return newest;
}

const nameOf = (firstDay: string) =>
	new Date(firstDay).toLocaleDateString("id-ID", {
		month: "long",
		year: "numeric",
		timeZone: "UTC",
	});

test("an open month shows its figures and says from when it can be closed", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const { month } = await thisMonth(api);
	const detail = await api.get<MonthDetail>(getGetMonthUrl(month.slice(0, 7)));
	await page.goto(MONTHS);
	await page.getByRole("link", { name: nameOf(month) }).click();
	await expect(
		page.getByRole("heading", { level: 1, name: nameOf(month) }),
	).toBeVisible();
	const next = new Date(`${month}T00:00:00Z`);
	next.setUTCMonth(next.getUTCMonth() + 1);
	const from = next.toISOString().slice(0, 10).split("-").reverse().join("-");
	await expect(page.getByText(`dapat ditutup mulai ${from}`)).toBeVisible();
	for (const name of ["Tutup bulan", "Buka lagi", "Tandai terkirim"]) {
		await expect(page.getByRole("button", { name })).toHaveCount(0);
	}

	const table = page.getByRole("table", {
		name: `Jumlah penduduk ${nameOf(month)}`,
	});
	for (const { name } of detail.rows) {
		await expect(
			table.getByRole("rowheader", { name: `Dusun ${name}` }),
		).toBeVisible();
	}
	await expect(
		table.getByRole("row").filter({ hasText: "Seluruh desa" }),
	).toBeVisible();
	await passes(page, "one month");
});

test("on a phone the recap scrolls inside its frame, with the keyboard too", async ({
	page,
}) => {
	const { month } = await thisMonth(await arrange(page.request));
	await page.setViewportSize({ width: 360, height: 800 });
	await page.goto(`${MONTHS}/${month.slice(0, 7)}`);
	const frame = page.getByRole("region", { name: "Jumlah penduduk" });
	await expect(frame).toBeVisible();
	const sizes = await frame.evaluate((box) => ({
		inside: box.scrollWidth - box.clientWidth,
		page: document.documentElement.scrollWidth - window.innerWidth,
	}));
	expect(sizes.inside).toBeGreaterThan(200);
	expect(sizes.page).toBeLessThanOrEqual(0);
	await frame.focus();
	await page.keyboard.press("ArrowRight");
	await expect
		.poll(() => frame.evaluate((box) => box.scrollLeft))
		.toBeGreaterThan(0);
	// The Hamlet stays in sight.
	await frame.evaluate((box) => box.scrollTo(box.scrollWidth, 0));
	const name = await frame
		.getByRole("rowheader", { name: "Seluruh desa" })
		.boundingBox();
	expect(name?.x).toBeGreaterThanOrEqual(0);
	expect(name?.x).toBeLessThan(40);
});

const SIGNERS: Signers = {
	village_head: {
		tenure: "00000000-0000-7000-8000-000000000001",
		name: "Karto",
		title: "Kepala Desa",
		kind: "acting",
	},
	secretary: {
		tenure: "00000000-0000-7000-8000-000000000002",
		name: "Rini",
		title: "Sekretaris Desa",
		kind: "definitive",
	},
	others: [
		{
			tenure: "00000000-0000-7000-8000-000000000003",
			name: "Budi",
			title: "Kaur Umum",
			kind: "definitive",
		},
	],
};
const [HEAD, SECRETARY, OTHER] = [
	SIGNERS.village_head?.tenure,
	SIGNERS.secretary?.tenure,
	SIGNERS.others[0]?.tenure,
];

const fixed = (page: Page, url: string, json: unknown) =>
	page.route(`**${url}`, (route) => route.fulfill({ json }));

test("an open month is printed as KONSEP, with both signers filled in", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const month = (await thisMonth(api)).month.slice(0, 7);
	const real = await api.get<Signers>(getGetSignersUrl());
	await page.goto(`${MONTHS}/${month}`);

	// With the Officials of this Village, whoever they are.
	await page.getByRole("button", { name: "Cetak buku rekapitulasi" }).click();
	let ask = page.getByRole("dialog", { name: "Cetak buku rekapitulasi" });
	await expect(ask).toContainText("dicetak dengan tulisan KONSEP");
	const left = ask.getByLabel("Tanda tangan kiri: kepala desa");
	const right = ask.getByLabel("Tanda tangan kanan: sekretaris");
	await expect(left).toHaveValue(real.village_head?.tenure ?? "");
	await expect(right).toHaveValue(real.secretary?.tenure ?? "");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	const sent = await printed(page, getPrintRecapUrl(month), () =>
		ask.getByRole("button", { name: "Siapkan PDF" }).click(),
	);
	expect(sent).toEqual({
		paper: "f4",
		village_head: real.village_head?.tenure ?? null,
		secretary: real.secretary?.tenure ?? null,
	});
	await expect(ask.getByRole("link", { name: "Buka PDF" })).toBeFocused();
	await ask.getByRole("button", { name: "Tutup" }).first().click();

	// With an acting village head, and somebody else for the secretary.
	await fixed(page, getGetSignersUrl(), SIGNERS);
	await page.reload();
	const url = getPrintMutationsUrl(month);
	await page.route(`**${url}`, (route) =>
		route.fulfill({ contentType: "application/pdf", body: "%PDF-1.7" }),
	);
	await page.getByRole("button", { name: "Cetak buku mutasi" }).click();
	ask = page.getByRole("dialog", { name: "Cetak buku mutasi" });
	const chosen = ask
		.getByLabel("Tanda tangan kiri: kepala desa")
		.locator("option:checked");
	await expect(chosen).toHaveText("Karto, Plt. Kepala Desa");
	await ask
		.getByLabel("Tanda tangan kanan: sekretaris")
		.selectOption({ label: "Budi, Kaur Umum" });
	expect(
		await printed(page, url, () =>
			ask.getByRole("button", { name: "Siapkan PDF" }).click(),
		),
	).toEqual({ paper: "f4", village_head: HEAD, secretary: OTHER });
});

test("without the list of signers nothing is printed, and it can be read again", async ({
	page,
}) => {
	const { month } = await thisMonth(await arrange(page.request));
	let down = true;
	await page.route(`**${getGetSignersUrl()}`, (route) =>
		down ? route.abort() : route.fulfill({ json: SIGNERS }),
	);
	await page.goto(`${MONTHS}/${month.slice(0, 7)}`);
	await page.getByRole("button", { name: "Cetak buku mutasi" }).click();
	const ask = page.getByRole("dialog", { name: "Cetak buku mutasi" });
	await expect(ask.getByRole("alert")).toContainText(
		"Daftar penanda tangan gagal dimuat.",
	);
	await expect(ask.getByRole("button", { name: "Siapkan PDF" })).toBeDisabled();
	down = false;
	await ask.getByRole("button", { name: "Coba lagi" }).click();
	await expect(ask.getByRole("button", { name: "Siapkan PDF" })).toBeEnabled();
});

const PAST = "2026-10";
const COUNT = { wni_l: 61, wni_p: 62, wna_l: 0, wna_p: 0 };
const NOBODY = { wni_l: 0, wni_p: 0, wna_l: 0, wna_p: 0 };
const FIGURES = {
	opening: { families: 40, people: COUNT },
	born: NOBODY,
	arrived: NOBODY,
	died: NOBODY,
	left: NOBODY,
	closing: { families: 40, people: COUNT },
};

const past = (
	line: Partial<MonthLine>,
	change: Partial<MonthDetail> = {},
): MonthDetail => ({
	line: {
		month: `${PAST}-01`,
		state: "open",
		ended: true,
		can: ["close"],
		closing: FIGURES.closing,
		...line,
	},
	rows: [{ id: "h1", name: "Mawar", counts: FIGURES, notes: [] }],
	total: FIGURES,
	difference: null,
	sent_note: null,
	...change,
});
const CLOSED = past({ state: "closed", can: ["reopen", "send"] });

/** The page of a month that is over, whose answer the test can change. */
async function aPastMonth(page: Page, first: MonthDetail) {
	const now = { detail: first };
	await page.route(`**${getGetMonthUrl(PAST)}`, (route) =>
		route.fulfill({ json: now.detail }),
	);
	await page.route(`**${getListMonthsUrl()}`, (route) =>
		route.fulfill({ json: [now.detail.line] }),
	);
	await fixed(page, getGetSignersUrl(), SIGNERS);
	await page.goto(`${MONTHS}/${PAST}`);
	return now;
}

const refuse = (route: Route, status: number, code: string, field?: string) =>
	route.fulfill({
		status,
		contentType: "application/problem+json",
		body: JSON.stringify({
			type: "about:blank",
			title: "",
			status,
			code: field ? "validation_failed" : code,
			...(field && { errors: [{ field, code }] }),
		}),
	});

test("a month is closed, and reopened", async ({ page }) => {
	const now = await aPastMonth(page, past({}));
	await passes(page, "a month to close");
	await page.getByRole("button", { name: "Tutup bulan" }).click();
	const close = page.getByRole("dialog", { name: "Tutup Oktober 2026?" });
	await expect(close).toContainText(
		"Selama belum ditandai terkirim, bulan ini masih dapat dibuka lagi.",
	);
	await expect(close).toContainText("123 orang dalam 40 KK");
	expect((await analyzeAxe(page)).violations).toEqual([]);

	// While the books are made, nothing closes the dialog.
	let answer = () => {};
	const answered = new Promise<void>((resolve) => {
		answer = resolve;
	});
	let sent: unknown;
	await page.route(`**${getCloseMonthUrl(PAST)}`, async (route) => {
		sent = route.request().postDataJSON();
		await answered;
		now.detail = CLOSED;
		await route.fulfill({ status: 204 });
	});
	await close.getByLabel("Kertas").selectOption("a4");
	await close.getByRole("button", { name: "Tutup bulan" }).click();
	await expect(close.getByRole("status")).toContainText(
		"Dua buku sedang disiapkan.",
	);
	await expect(close.getByRole("button", { name: "Batal" })).toBeDisabled();
	await page.keyboard.press("Escape");
	await close.getByRole("button", { name: "Tutup", exact: true }).click();
	await expect(close).toBeVisible();
	answer();
	await expect(close).toHaveCount(0);
	expect(sent).toEqual({
		paper: "a4",
		village_head: HEAD,
		secretary: SECRETARY,
	});
	await expect(page.getByText("Sudah ditutup, belum dikirim")).toBeVisible();
	await passes(page, "a closed month");

	// Its prints are stored, so nothing about them is asked.
	await page.getByRole("button", { name: "Cetak buku mutasi" }).click();
	const print = page.getByRole("dialog", { name: "Cetak buku mutasi" });
	await expect(print).toContainText("disimpan saat bulan ini ditutup");
	await expect(print.getByRole("combobox")).toHaveCount(0);
	await print.getByRole("button", { name: "Tutup" }).first().click();

	await page.route(`**${getReopenMonthUrl(PAST)}`, async (route) => {
		now.detail = past({});
		await route.fulfill({ status: 204 });
	});
	await page.getByRole("button", { name: "Buka lagi" }).click();
	const reopen = page.getByRole("dialog", { name: "Buka lagi Oktober 2026?" });
	await expect(reopen).toContainText("yang tersimpan akan dihapus");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await reopen.getByRole("button", { name: "Buka lagi" }).click();
	await expect(reopen).toHaveCount(0);
	await expect(page.getByRole("button", { name: "Tutup bulan" })).toBeVisible();
});

test("sending says it is final, asks for the password, and needs a date", async ({
	page,
}) => {
	const now = await aPastMonth(page, CLOSED);
	await page.getByRole("button", { name: "Tandai terkirim" }).click();
	const ask = page.getByRole("dialog", {
		name: "Tandai Oktober 2026 terkirim?",
	});
	await expect(ask).toContainText("tidak dapat dibuka atau diubah lagi");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	const day = ask.getByLabel("Tanggal dikirim");
	const press = ask.getByRole("button", { name: "Tandai terkirim" });
	await press.click();
	await expect(day).toBeFocused();
	await expect(day).toHaveAttribute("aria-invalid", "true");
	await day.fill("31-10-2026");
	await press.click();
	await expect(ask).toContainText("sesudah bulan itu berakhir");
	await day.fill("3-11-2026");

	const url = getSendMonthUrl(PAST);
	const note = ask.getByLabel("Catatan (boleh kosong)");
	await note.fill("Nomor 9900000000000001");
	await page.route(
		`**${url}`,
		(route) => refuse(route, 422, "number_in_text", "note"),
		{ times: 1 },
	);
	await press.click();
	await expect(note).toBeFocused();
	await note.fill("Surat pengantar 470/12");

	let sent: unknown;
	await page.route(`**${url}`, async (route) => {
		sent = route.request().postDataJSON();
		now.detail = past(
			{ state: "sent", can: [], sent_on: "2026-11-03" },
			{ sent_note: "Surat pengantar 470/12" },
		);
		// The answer is lost.
		await route.abort();
	});
	await requireSudoOnce(page, url);
	await press.click();
	const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });
	await sudo.getByLabel("Kata sandi").fill(ADMINISTRATORS.village.password);
	await sudo.getByLabel("Kata sandi").press("Enter");
	await expect(page.getByText("Terkirim 03-11-2026")).toBeVisible();
	await expect(ask).toHaveCount(0);
	expect(sent).toEqual({
		sent_on: "2026-11-03",
		note: "Surat pengantar 470/12",
	});
	await expect(page.getByText("Catatan: Surat pengantar 470/12")).toBeVisible();
	await expect(
		page.getByRole("button", { name: /Tutup bulan|Buka lagi|Tandai/ }),
	).toHaveCount(0);
	await passes(page, "a sent month");
});

test("a month that changed while it was closed is shown again, not closed", async ({
	page,
}) => {
	const now = await aPastMonth(page, past({}));
	let tries = 0;
	await page.route(`**${getCloseMonthUrl(PAST)}`, (route) => {
		tries += 1;
		const total = {
			...FIGURES,
			closing: { families: 41, people: { ...COUNT, wni_l: 70 } },
		};
		now.detail = past({}, { total });
		return refuse(route, 409, "month_changed");
	});
	await page.getByRole("button", { name: "Tutup bulan" }).click();
	const ask = page.getByRole("dialog", { name: "Tutup Oktober 2026?" });
	await ask.getByRole("button", { name: "Tutup bulan" }).click();
	await expect(ask).toHaveCount(0);
	await expect(page.getByRole("alert")).toContainText(
		"Ada yang baru saja dicatat, jadi Oktober 2026 belum ditutup.",
	);
	await expect(
		page.getByRole("row").filter({ hasText: "Seluruh desa" }),
	).toContainText("132");
	expect(tries).toBe(1);
	// The next press starts anew.
	await page.getByRole("button", { name: "Tutup bulan" }).click();
	await expect(ask).toContainText("132 orang dalam 41 KK");
	await expect(page.getByText("Ada yang baru saja dicatat")).toHaveCount(0);
});

test("a refused closing says why and can be tried again", async ({ page }) => {
	await aPastMonth(page, past({}));
	await page.route(`**${getCloseMonthUrl(PAST)}`, (route) =>
		refuse(route, 503, "print_busy"),
	);
	await page.getByRole("button", { name: "Tutup bulan" }).click();
	const ask = page.getByRole("dialog", { name: "Tutup Oktober 2026?" });
	const press = ask.getByRole("button", { name: "Tutup bulan" });
	await press.click();
	await expect(ask.getByRole("alert")).toContainText("Coba lagi sebentar lagi");
	await expect(press).toBeEnabled();
});

test("a difference shows an alert that says what to do", async ({ page }) => {
	await aPastMonth(page, past({ can: [] }, { difference: 2 }));
	const alert = page.getByRole("alert");
	await expect(alert).toContainText("2 orang terhitung berbeda");
	await expect(alert).toContainText("Hubungi pengelola server");
	await expect(page.getByRole("button", { name: "Tutup bulan" })).toHaveCount(
		0,
	);
	await passes(page, "a month that does not add up");
});

test("a month waits for the one before it, and leads there", async ({
	page,
}) => {
	const line = past({ can: [] }).line;
	await aPastMonth(page, past({ can: [] }));
	await page.route(`**${getListMonthsUrl()}`, (route) =>
		route.fulfill({
			json: [
				line,
				{ ...line, month: "2026-09-01", state: "closed", closing: null },
			],
		}),
	);
	await page.reload();
	await expect(
		page.getByRole("link", { name: "September 2026" }),
	).toHaveAttribute("href", `${MONTHS}/2026-09`);
	// Without figures there is nothing to open.
	await page.goto(MONTHS);
	const row = page.getByRole("row").filter({ hasText: "September 2026" });
	await expect(row).toContainText("Belum dapat dihitung.");
	await expect(row.getByRole("link")).toHaveCount(0);
});

test("a User who may only read sees a month without its buttons", async ({
	page,
}) => {
	await onlyReading(page);
	await aPastMonth(page, CLOSED);
	await expect(page.getByRole("table")).toBeVisible();
	await expect(
		page.getByRole("button", { name: /Buka lagi|Tandai terkirim/ }),
	).toHaveCount(0);
	await expect(
		page.getByRole("button", { name: "Cetak buku mutasi" }),
	).toBeVisible();
});

test("a month that is not there says so", async ({ page }) => {
	for (const month of ["2001-01", "desember"]) {
		await page.goto(`${MONTHS}/${month}`);
		await expect(page.getByRole("alert")).toHaveText(
			"Bulan ini tidak ada dalam rekapitulasi.",
		);
	}
});

test("the dashboard shows what waits, and leads to it", async ({ page }) => {
	const waiting = {
		months: [] as string[],
		without_nik: 0,
		without_card_number: 0,
	};
	await page.route("**/api/admin/dashboard", async (route) => {
		const response = await route.fetch();
		const json = (await response.json()) as Dashboard;
		expect(json.population_waiting).toBeTruthy();
		await route.fulfill({
			response,
			json: { ...json, population_waiting: waiting },
		});
	});
	const box = page.getByRole("region", { name: "Data penduduk" });
	await page.goto("/admin");
	await expect(box).toContainText("Tidak ada yang menunggu.");

	Object.assign(waiting, {
		months: ["2026-10-01", "2026-11-01"],
		without_nik: 1204,
		without_card_number: 3,
	});
	await page.reload();
	await expect(box.getByRole("listitem")).toHaveCount(4);
	await expect(box.getByRole("listitem").first()).toContainText(
		"Rekap Oktober 2026",
	);
	await expect(
		box.getByRole("link", { name: "Rekap Oktober 2026" }),
	).toHaveAttribute("href", `${MONTHS}/2026-10`);
	await passes(page, "the dashboard");
	// The filter goes in the body of the search, never in the address.
	const asked = async (row: string, url: string) => {
		const request = page.waitForRequest((sent) => sent.url().endsWith(url));
		await box.getByRole("button", { name: row }).click();
		return (await request).postDataJSON().filter;
	};
	expect(
		await asked("1.204 orang belum punya NIK", getSearchResidentsUrl()),
	).toEqual({ nik: "missing" });
	await expect(page).toHaveURL(/\/kependudukan\/penduduk$/);
	await page.goBack();
	expect(
		await asked("3 keluarga belum punya nomor KK", getSearchFamiliesUrl()),
	).toEqual({ card_number_missing: true });
	await expect(page).toHaveURL(/\/kependudukan\/keluarga$/);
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
