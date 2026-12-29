import { randomUUID } from "node:crypto";
import { resolve } from "node:path";
import { expect, type Locator, type Page, test } from "@playwright/test";
import type {
	FamilyDetail,
	LockCheck,
	PopulationStatus,
	Signers,
} from "../src/api/generated/model";
import {
	getGetLockCheckUrl,
	getGetPopulationStatusUrl,
	getGetSignersUrl,
	getListMonthsUrl,
	getLockBaselineUrl,
	getPrintCheckListUrl,
	getPrintMutationsUrl,
	getPrintRecapUrl,
	getPrintResidentRegisterUrl,
	getPrintStayRegisterUrl,
	getRecordDeathUrl,
	getSetRtCheckUrl,
	getUndoLockUrl,
} from "../src/api/generated/population/population";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	type Api,
	aFamily,
	anRt,
	arrange,
	removeFamily,
	sessionFile,
	tag,
	theImportedRts,
} from "./helpers/arrange";
import {
	holdScreens,
	onlyReading,
	passes,
	printed,
	requireSudoOnce,
} from "./helpers/pages";

// The lock of the Baseline (D-78) and what comes after it, in this order: the
// last test records an event, and from then on the lock stays.
test.use({
	viewport: { width: 1280, height: 800 },
	storageState: sessionFile("village"),
});

const DATA = "/admin/kependudukan/data-awal";
const MONTHS = "/admin/kependudukan/rekap";
const BOOKS = "/admin/kependudukan/cetak";

const statusOf = (api: Api) =>
	api.get<PopulationStatus>(getGetPopulationStatusUrl());
const checkOf = (api: Api) => api.get<LockCheck>(getGetLockCheckUrl());

/** A Family that lacks nothing the lock asks for. */
const aWholeFamily = (api: Api, rtId: string, head: string) =>
	aFamily(api, rtId, [
		{
			name: head,
			sex: "male",
			relationship: "head",
			birth_date: "1980-03-12",
			citizenship: "wni",
		},
		{
			name: "Wagiyem",
			sex: "female",
			relationship: "wife",
			birth_date: "1983-07-15",
			citizenship: "wni",
		},
	]);

// As a retry finds it: an earlier attempt may have locked.
async function unlocked(api: Api): Promise<void> {
	if (!(await statusOf(api)).locked) return;
	await api.sudo(ADMINISTRATORS.village.password);
	await api.post(getUndoLockUrl());
}

/** Removes the Families that other specs left unfinished, and ticks the RTs. */
async function readyToLock(api: Api): Promise<LockCheck> {
	await unlocked(api);
	const { blocking } = await checkOf(api);
	const unfinished = new Set(
		blocking.flatMap(({ family }) => (family ? [family.id] : [])),
	);
	for (const id of unfinished) await removeFamily(api, id);
	for (const { place } of (await checkOf(api)).blocking) {
		if (!place) continue;
		await api.put(getSetRtCheckUrl(place.rt_id), { checked: true });
	}
	const check = await checkOf(api);
	expect(check.blocking).toEqual([]);
	return check;
}

async function locked(api: Api): Promise<void> {
	if ((await statusOf(api)).locked) return;
	const { first_months } = await readyToLock(api);
	await api.sudo(ADMINISTRATORS.village.password);
	await api.post(getLockBaselineUrl(), { first_month: first_months[0] });
}

const monthName = (firstDay: string) =>
	new Date(firstDay).toLocaleDateString("id-ID", {
		month: "long",
		year: "numeric",
		timeZone: "UTC",
	});

// As when the User comes back to the tab, which reads the screen's data again.
const comeBack = (page: Page) =>
	page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));

/** The dialog of the lock, with a month chosen. */
async function askToLock(page: Page, month: string): Promise<Locator> {
	await page.goto(DATA);
	await page.getByRole("button", { name: "Kunci data awal" }).click();
	const ask = page.getByRole("dialog", { name: "Kunci data awal?" });
	await ask.getByLabel("Bulan pertama yang direkap").selectOption(month);
	return ask;
}

// Escape and the X while a request is on its way, then an answer that is lost.
async function staysWhileSending(
	page: Page,
	url: string,
	ask: Locator,
	send: Locator,
): Promise<void> {
	let answer = () => {};
	const answered = new Promise<void>((resolve) => {
		answer = resolve;
	});
	await page.route(
		`**${url}`,
		async (route) => {
			await answered;
			await route.abort();
		},
		{ times: 1 },
	);
	await send.click();
	await expect(send).toBeDisabled();
	await page.keyboard.press("Escape");
	await ask.getByRole("button", { name: "Tutup", exact: true }).last().click();
	await expect(ask).toBeVisible();
	answer();
	await expect(ask.getByRole("alert")).toBeVisible();
	await page.keyboard.press("Escape");
	await expect(ask).toHaveCount(0);
}

/** The items of Kependudukan in the menu. */
const menuOf = (page: Page): Locator =>
	page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: /^(Data awal|Rekap bulanan)$/ });

test("the lock lists what is missing, with links to the RT and the Family", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await readyToLock(api);
	const rt = await anRt(api);
	const heads = [1, 2, 3, 4, 5].map((n) => `Sutrisno ${n} ${tag()}`);
	const families: FamilyDetail[] = [];
	for (const name of heads) {
		families.push(
			await aFamily(api, rt.id, [
				{ name, sex: "male", relationship: "head", citizenship: "wni" },
			]),
		);
	}
	await page.goto(DATA);
	const panel = page.getByRole("region", { name: "Kunci data awal" });
	await expect(
		panel.getByText("1 RT belum ditandai sudah diperiksa"),
	).toBeVisible();
	await expect(
		panel.getByRole("heading", {
			name: "5 orang belum diisi tanggal lahirnya",
		}),
	).toBeVisible();
	await expect(
		panel.getByRole("heading", { name: /orang belum diisi NIK-nya$/ }),
	).toBeVisible();
	await expect(
		panel.getByRole("button", { name: "Kunci data awal" }),
	).toHaveCount(0);

	// A long list is folded.
	const missing = panel.getByRole("list", {
		name: "5 orang belum diisi tanggal lahirnya",
	});
	await expect(missing.getByRole("link")).toHaveCount(3);
	await panel
		.getByRole("button", {
			name: "Tampilkan semua (5 orang belum diisi tanggal lahirnya)",
		})
		.click();
	await expect(missing.getByRole("link")).toHaveCount(5);
	await passes(page, "the lock's list");

	await missing.getByRole("link", { name: heads[4] }).click();
	await expect(page).toHaveURL(new RegExp(`/keluarga/${families[4]?.id}$`));
	await page.goBack();
	await panel.getByRole("link", { name: rt.label }).click();
	await expect(page).toHaveURL(new RegExp(`${DATA}/rt/${rt.id}$`));
	for (const { id } of families) await removeFamily(api, id);
});

test("before the lock the books of a month say when they come", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	await page.goto(BOOKS);
	for (const name of ["Buku mutasi penduduk", "Buku rekapitulasi"]) {
		const book = page.getByRole("listitem").filter({ hasText: name });
		await expect(book).toContainText("Tersedia setelah data awal dikunci.");
		await expect(book.getByRole("button")).toHaveCount(0);
	}
	await expect(
		page.getByRole("button", { name: "Cetak buku induk" }),
	).toBeVisible();
});

test("before the lock Rekap bulanan leads to Data awal", async ({ page }) => {
	const api = await arrange(page.request);
	await unlocked(api);
	await page.goto(MONTHS);
	await expect(page).toHaveURL(new RegExp(`${DATA}$`));
});

test("a User who may only read is not offered the lock", async ({ page }) => {
	const api = await arrange(page.request);
	await readyToLock(api);
	await onlyReading(page);
	await page.goto(DATA);
	await expect(page.getByRole("table").first()).toBeVisible();
	await expect(
		page.getByRole("region", { name: "Kunci data awal" }),
	).toHaveCount(0);
	await expect(
		page.getByRole("button", { name: "Kunci data awal" }),
	).toHaveCount(0);
});

test("a status or a check that does not come says so", async ({ page }) => {
	const api = await arrange(page.request);
	await readyToLock(api);
	const status = `**${getGetPopulationStatusUrl()}`;
	await page.route(status, (route) => route.abort());
	await page.goto(DATA);
	const failed = page
		.getByRole("alert")
		.filter({ hasText: "Status penguncian data gagal dimuat." });
	await expect(failed).toBeVisible();
	await page.unroute(status);
	await failed.getByRole("button", { name: "Coba lagi" }).click();
	const panel = page.getByRole("region", { name: "Kunci data awal" });
	const lock = panel.getByRole("button", { name: "Kunci data awal" });
	await expect(lock).toBeVisible();
	await expect(failed).toHaveCount(0);

	// The old answer stands, and is marked as old.
	const check = `**${getGetLockCheckUrl()}`;
	await page.route(check, (route) => route.abort());
	await comeBack(page);
	await expect(panel.getByRole("alert")).toContainText("gagal dimuat ulang");
	await expect(lock).toBeVisible();
	await page.unroute(check);
	await panel.getByRole("button", { name: "Muat ulang" }).click();
	await expect(panel.getByRole("alert")).toHaveCount(0);
});

test("the dialog of the lock stays while its request runs", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const { first_months } = await readyToLock(api);
	const ask = await askToLock(page, first_months[0] ?? "");
	await staysWhileSending(
		page,
		getLockBaselineUrl(),
		ask,
		ask.getByRole("button", { name: /^(Kunci data awal|Mengunci…)$/ }),
	);
	expect((await statusOf(api)).locked).toBe(false);
});

test("the lock and its undo are held until the next screen is there", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const { first_months } = await readyToLock(api);
	const ask = await askToLock(page, first_months[0] ?? "");
	await api.sudo(ADMINISTRATORS.village.password);
	// Presses while no other screen comes, as on a slow line.
	const press = async (url: string, button: Locator, busy: Locator) => {
		const { release } = await holdScreens(page);
		const answered = page.waitForResponse(`**${url}`);
		const next = page.waitForRequest("**/admin-app/js/async/**");
		await button.click();
		await answered;
		await next;
		await expect(busy).toBeDisabled();
		release();
	};
	await press(
		getLockBaselineUrl(),
		ask.getByRole("button", { name: "Kunci data awal" }),
		ask.getByRole("button", { name: "Mengunci…" }),
	);
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(ask).toHaveCount(0);
	await page.reload();
	await page.getByRole("button", { name: "Batalkan penguncian" }).click();
	const undo = page.getByRole("dialog", { name: "Batalkan penguncian?" });
	await press(
		getUndoLockUrl(),
		undo.getByRole("button", { name: "Batalkan penguncian" }),
		undo.getByRole("button", { name: "Membatalkan…" }),
	);
	await expect(page).toHaveURL(new RegExp(`${DATA}$`));
	await expect(undo).toHaveCount(0);
});

// What the public site says of the figures, as a visitor without a session gets
// it: from the web server's cache, which only a purge empties before its five
// minutes are over.
async function publicSite(visitor: Page, figures: "shown" | "absent") {
	const shown = figures === "shown";
	const home = await visitor.goto("/");
	expect(home?.status()).toBe(200);
	await expect(visitor.locator("#penduduk-judul")).toHaveCount(shown ? 1 : 0);
	await expect(visitor.locator('header nav a[href="/penduduk"]')).toHaveCount(
		shown ? 1 : 0,
	);
	const figuresPage = await visitor.goto("/penduduk");
	expect(figuresPage?.status()).toBe(shown ? 200 : 404);
	const sitemap = await visitor.request.get("/sitemap.xml");
	expect(sitemap.status()).toBe(200);
	const address = "/penduduk</loc>";
	if (shown) expect(await sitemap.text()).toContain(address);
	else expect(await sitemap.text()).not.toContain(address);
	return { home, figuresPage };
}

test("the public figures come with the lock and go with its undo, at once", async ({
	page,
	browser,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months } = await readyToLock(api);
	const context = await browser.newContext({ storageState: ANONYMOUS });
	const visitor = await context.newPage();
	// Kept in the cache, so an answer that changes later was purged.
	const cached = async (path: string) => {
		await visitor.goto(path);
		const again = await visitor.goto(path);
		expect(again?.headers()["x-cache"], path).toBe("HIT");
	};

	await cached("/");
	await publicSite(visitor, "absent");

	await api.sudo(ADMINISTRATORS.village.password);
	await api.post(getLockBaselineUrl(), { first_month: first_months[0] });
	const locked = await publicSite(visitor, "shown");
	expect(locked.home?.headers()["x-cache"]).toBe("MISS");

	await cached("/");
	await cached("/penduduk");
	await api.sudo(ADMINISTRATORS.village.password);
	await api.post(getUndoLockUrl());
	const undone = await publicSite(visitor, "absent");
	expect(undone.home?.headers()["x-cache"]).toBe("MISS");
	await context.close();
});

test("a colleague who locked first is not taken for oneself", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months } = await readyToLock(api);
	const [thisMonth = "", nextMonth = ""] = first_months;
	const ask = await askToLock(page, nextMonth);
	await api.sudo(ADMINISTRATORS.village.password);
	await api.post(getLockBaselineUrl(), { first_month: thisMonth });
	await ask.getByRole("button", { name: "Kunci data awal" }).click();
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(
		page.getByText(
			`Data awal sudah dikunci orang lain. Bulan pertama: ${monthName(thisMonth)}.`,
		),
	).toBeVisible();
	await expect(
		page.getByText("Data awal sudah dikunci.", { exact: true }),
	).toHaveCount(0);
});

test("a lock whose answer was lost succeeds on the next press", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months } = await readyToLock(api);
	const ask = await askToLock(page, first_months[0] ?? "");
	await api.sudo(ADMINISTRATORS.village.password);
	await page.route(
		`**${getLockBaselineUrl()}`,
		async (route) => {
			await route.fetch();
			await route.abort();
		},
		{ times: 1 },
	);
	// The line is so bad that the screen cannot look for itself either.
	const status = `**${getGetPopulationStatusUrl()}`;
	await page.route(status, (route) => route.abort());
	const send = ask.getByRole("button", { name: "Kunci data awal" });
	await send.click();
	await expect(ask.getByRole("alert")).toBeVisible();
	await page.unroute(status);
	await send.click();
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(
		page.getByText("Data awal sudah dikunci.", { exact: true }),
	).toBeVisible();
});

test("the dialog of the lock gives up on a status that never comes", async ({
	page,
}) => {
	// Half a minute is too long for a test.
	await page.addInitScript(() => {
		const timeout = AbortSignal.timeout.bind(AbortSignal);
		AbortSignal.timeout = (ms) => timeout(Math.min(ms, 3000));
	});
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months } = await readyToLock(api);
	const month = first_months[0] ?? "";
	const ask = await askToLock(page, month);
	await api.sudo(ADMINISTRATORS.village.password);
	await api.post(getLockBaselineUrl(), { first_month: month });
	await page.route(`**${getGetPopulationStatusUrl()}`, () => {});
	await ask.getByRole("button", { name: "Kunci data awal" }).click();
	await expect(ask.getByRole("alert")).toHaveText(
		"Koneksi terputus. Coba lagi.",
		{ timeout: 10_000 },
	);
	await page.keyboard.press("Escape");
	await expect(ask).toHaveCount(0);
});

test("an open page follows a colleague who locks or undoes the lock", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months } = await readyToLock(api);
	const lock = async () => {
		await api.sudo(ADMINISTRATORS.village.password);
		await api.post(getLockBaselineUrl(), { first_month: first_months[0] });
	};
	await page.goto(DATA);
	await expect(menuOf(page)).toHaveText(["Data awal"]);
	await lock();
	await comeBack(page);
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);

	await expect(page.getByRole("table")).toBeVisible();
	await unlocked(api);
	await comeBack(page);
	await expect(page).toHaveURL(new RegExp(`${DATA}$`));
	await expect(menuOf(page)).toHaveText(["Data awal"]);

	await page.goto(BOOKS);
	const mutations = page.getByRole("button", { name: "Cetak buku mutasi" });
	await expect(mutations).toHaveCount(0);
	await lock();
	await comeBack(page);
	await expect(mutations).toBeVisible();
});

/** A Village that is ready, an RT of it, and a colleague who can lock it. */
async function aColleague(api: Api) {
	await unlocked(api);
	const rt = await anRt(api);
	const family = await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months } = await readyToLock(api);
	return {
		rt,
		family,
		lock: async () => {
			await api.sudo(ADMINISTRATORS.village.password);
			await api.post(getLockBaselineUrl(), { first_month: first_months[0] });
		},
	};
}

const lockedMeanwhile = (page: Page): Locator =>
	page.getByRole("alert").filter({
		hasText:
			"Data awal baru saja dikunci orang lain. Isian ini tidak dapat disimpan lagi. Salin yang masih diperlukan, lalu buka Rekap bulanan.",
	});

/** The way out of the alert asks first, and then leads to Rekap bulanan. */
async function asksBeforeLeaving(page: Page, kept: () => Promise<void>) {
	const away = lockedMeanwhile(page).getByRole("link", {
		name: "Rekap bulanan",
	});
	const ask = page.getByRole("dialog", { name: "Perubahan belum disimpan" });
	await away.click();
	await ask.getByRole("button", { name: "Tetap di sini" }).click();
	await expect(ask).toHaveCount(0);
	await kept();
	await away.click();
	await ask.getByRole("button", { name: "Tinggalkan" }).click();
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);
}

test("a half-typed Family stays when a colleague locks", async ({ page }) => {
	const api = await arrange(page.request);
	const { rt, lock } = await aColleague(api);
	await page.goto(`${DATA}/rt/${rt.id}/baru`);
	const name = page.getByLabel("Nama anggota 1");
	await name.fill("Wagiyem");
	await lock();
	await comeBack(page);
	await expect(lockedMeanwhile(page)).toBeVisible();
	await expect(name).toHaveValue("Wagiyem");
	await passes(page, "a form that was locked meanwhile");
	await asksBeforeLeaving(page, () => expect(name).toHaveValue("Wagiyem"));
});

test("a Family whose save the lock refuses stays as it was typed", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const { rt, lock } = await aColleague(api);
	await page.goto(`${DATA}/rt/${rt.id}/baru`);
	const name = page.getByLabel("Nama anggota 1");
	await name.fill("Wagiyem");
	await page.getByLabel("L/P anggota 1").selectOption("female");
	await lock();
	await page
		.getByRole("button", { name: "Simpan, lanjut KK berikutnya" })
		.click();
	await expect(lockedMeanwhile(page)).toBeVisible();
	await expect(name).toHaveValue("Wagiyem");

	// Whoever goes elsewhere gets there, and not to Rekap bulanan.
	await page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Penduduk", exact: true })
		.click();
	await page
		.getByRole("dialog", { name: "Perubahan belum disimpan" })
		.getByRole("button", { name: "Tinggalkan" })
		.click();
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);
	await expect(
		page.getByRole("heading", { level: 1, name: "Penduduk" }),
	).toBeVisible();
	await expect(page).toHaveURL(/\/kependudukan\/penduduk$/);
});

test("a form without unsaved input follows a colleague's lock", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const { rt, lock } = await aColleague(api);
	const form = `${DATA}/rt/${rt.id}/baru`;
	await page.goto(form);
	const name = page.getByLabel("Nama anggota 1");
	await expect(name).toBeVisible();
	await lock();
	await comeBack(page);
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));

	// The same once what was typed is taken out again.
	await unlocked(api);
	await page.goto(form);
	await name.fill("Wagiyem");
	await lock();
	await comeBack(page);
	await expect(lockedMeanwhile(page)).toBeVisible();
	await name.fill("");
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);
});

// A correction is still saved after the lock, so nothing is said over it.
test("a corrected Family is saved though a colleague locks", async ({
	page,
}) => {
	const api = await arrange(page.request);
	const { family, lock } = await aColleague(api);
	await page.goto(`/admin/kependudukan/keluarga/${family.id}/ubah`);
	const name = page.getByLabel("Nama anggota 2");
	await name.fill("Wagiyem Lestari");
	await lock();
	const read = page.waitForResponse(`**${getGetPopulationStatusUrl()}`);
	await comeBack(page);
	await read;
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await expect(page).toHaveURL(new RegExp(`/keluarga/${family.id}$`));
	await expect(
		page.getByRole("link", { name: "Wagiyem Lestari" }),
	).toBeVisible();
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);
});

test("a member added while a colleague locks is refused", async ({ page }) => {
	const api = await arrange(page.request);
	const { family, lock } = await aColleague(api);
	await page.goto(`/admin/kependudukan/keluarga/${family.id}/ubah`);
	await page.getByRole("button", { name: "Tambah anggota" }).click();
	await page.getByLabel("Nama anggota 3").fill("Rini");
	await page.getByLabel("L/P anggota 3").selectOption({ label: "P" });
	await page.getByLabel("Hubungan anggota 3").selectOption({ label: "Anak" });
	await lock();
	// The refusal alone says that the menu is another one by now.
	const read = page.waitForResponse(`**${getGetPopulationStatusUrl()}`);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await expect(
		page.getByRole("alert").filter({
			hasText:
				"Data awal sudah dikunci. Anggota keluarga hanya bertambah atau berkurang lewat pencatatan peristiwa.",
		}),
	).toBeVisible();
	await read;
	await page
		.getByRole("navigation", { name: "Menu admin" })
		.getByRole("link", { name: "Penduduk", exact: true })
		.click();
	await page
		.getByRole("dialog", { name: "Perubahan belum disimpan" })
		.getByRole("button", { name: "Tinggalkan" })
		.click();
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);
});

test("the choices of an import stay when a colleague locks", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	await theImportedRts(api);
	const { lock } = await aColleague(api);
	const chooseTheFile = async () => {
		await page.goto(`${DATA}/impor`);
		const chooser = page.waitForEvent("filechooser");
		await page.getByRole("button", { name: "Pilih berkas" }).click();
		await (await chooser).setFiles(
			resolve(
				import.meta.dirname,
				"../../api/tests/fixtures/import/prodeskel.xls",
			),
		);
		await expect(word).toBeVisible();
	};
	const word = page.getByLabel("Sepupu Jauh");
	await chooseTheFile();
	await word.selectOption({ label: "Famili Lain" });
	await lock();
	await comeBack(page);
	await expect(lockedMeanwhile(page)).toBeVisible();
	await expect(word).toHaveValue("relative");
	await asksBeforeLeaving(page, () => expect(word).toHaveValue("relative"));

	// A file alone is no input: it can be chosen again.
	await unlocked(api);
	await chooseTheFile();
	await lock();
	await comeBack(page);
	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
});

test("the data is locked, and the menu changes without a reload", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	const { first_months, people } = await readyToLock(api);
	const [thisMonth = "", nextMonth = ""] = first_months;
	await page.goto(DATA);
	await expect(menuOf(page)).toHaveText(["Data awal"]);
	// Gone after a reload.
	await page.evaluate(() => {
		document.body.dataset.stayed = "";
	});

	await page.getByRole("button", { name: "Kunci data awal" }).click();
	const ask = page.getByRole("dialog", { name: "Kunci data awal?" });
	await expect(ask).toContainText(
		`${new Intl.NumberFormat("id-ID").format(people)} orang`,
	);
	await expect(ask).toContainText(
		"Orang dan keluarga tidak dapat dihapus lagi.",
	);
	await expect(ask).toContainText(
		"Jumlah penduduk langsung tampil di situs desa, tanpa nama.",
	);
	await expect(ask).toContainText(
		"Penguncian hanya dapat dibatalkan selama belum ada perubahan apa pun yang dicatat, termasuk pindah RT dan perbaikan jenis kelamin atau kewarganegaraan. Setelah itu bulan pertama juga tidak dapat diganti.",
	);
	const month = ask.getByLabel("Bulan pertama yang direkap");
	await expect(month.getByRole("option")).toHaveText([
		"Pilih bulan",
		`${monthName(thisMonth)} (bulan ini)`,
		`${monthName(nextMonth)} (bulan depan)`,
	]);
	const lock = ask.getByRole("button", { name: "Kunci data awal" });
	// Without a month nothing is sent.
	await lock.click();
	await expect(month).toBeFocused();
	expect((await statusOf(api)).locked).toBe(false);
	await month.selectOption(thisMonth);
	expect((await analyzeAxe(page)).violations).toEqual([]);

	await requireSudoOnce(page, getLockBaselineUrl());
	await lock.click();
	const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });
	await sudo.getByLabel("Kata sandi").fill(ADMINISTRATORS.village.password);
	await sudo.getByLabel("Kata sandi").press("Enter");

	await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	await expect(
		page.getByRole("heading", { level: 1, name: "Rekap bulanan" }),
	).toBeVisible();
	await expect(menuOf(page)).toHaveText(["Rekap bulanan"]);
	await expect(page.locator("body[data-stayed]")).toHaveCount(1);
	expect(await statusOf(api)).toMatchObject({
		locked: true,
		can_undo: true,
		first_month: thisMonth,
	});

	// Whoever still has an old address gets there too.
	for (const path of [DATA, `${DATA}/impor`, `${DATA}/rt/${rt.id}`]) {
		await page.goto(path);
		await expect(page).toHaveURL(new RegExp(`${MONTHS}$`));
	}
});

test("a Family's RT leads to the Families of that RT", async ({ page }) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	const name = `Sutrisno ${tag()}`;
	const family = await aWholeFamily(api, rt.id, name);
	await locked(api);
	await page.goto(`/admin/kependudukan/keluarga/${family.id}`);
	// Not a link: a new tab would not know which RT was meant.
	await expect(page.getByRole("link", { name: rt.label })).toHaveCount(0);
	await page.getByRole("button", { name: rt.label }).click();
	await expect(
		page.getByRole("heading", { level: 1, name: "Keluarga" }),
	).toBeVisible();
	await expect(page.getByText("1 keluarga", { exact: true })).toBeVisible();
	await expect(page.getByRole("link", { name })).toBeVisible();
});

test("Rekap bulanan lists the months, and the lock is undone there", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await locked(api);
	const { first_month: first } = await statusOf(api);
	const undo = page.getByRole("button", { name: "Batalkan penguncian" });
	await page.goto(MONTHS);
	await expect(
		page.getByRole("row").filter({ hasText: monthName(first ?? "") }),
	).toContainText("Sedang berjalan");
	await expect(undo).toBeVisible();
	await passes(page, "Rekap bulanan");

	await undo.click();
	const ask = page.getByRole("dialog", { name: "Batalkan penguncian?" });
	await expect(ask).toContainText(
		"Rekap bulanan berhenti sampai data dikunci kembali.",
	);
	await expect(ask).toContainText("Angka penduduk hilang dari situs desa.");
	expect((await analyzeAxe(page)).violations).toEqual([]);
	await ask.getByRole("button", { name: "Tutup" }).first().click();
	await expect(ask).toHaveCount(0);
	expect((await statusOf(api)).locked).toBe(true);

	await undo.click();
	await staysWhileSending(
		page,
		getUndoLockUrl(),
		ask,
		ask.getByRole("button", { name: /^(Batalkan penguncian|Membatalkan…)$/ }),
	);

	await undo.click();
	await requireSudoOnce(page, getUndoLockUrl());
	await ask.getByRole("button", { name: "Batalkan penguncian" }).click();
	const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });
	await sudo.getByLabel("Kata sandi").fill(ADMINISTRATORS.village.password);
	await sudo.getByLabel("Kata sandi").press("Enter");
	await expect(page).toHaveURL(new RegExp(`${DATA}$`));
	await expect(menuOf(page)).toHaveText(["Data awal"]);
	expect((await statusOf(api)).locked).toBe(false);
});

test("every book is printed from one page", async ({ page }) => {
	const api = await arrange(page.request);
	await unlocked(api);
	const rt = await anRt(api);
	await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	await locked(api);
	const month = (await statusOf(api)).first_month?.slice(0, 7) ?? "";
	const signers = await api.get<Signers>(getGetSignersUrl());
	const signed = {
		village_head: signers.village_head?.tenure ?? null,
		secretary: signers.secretary?.tenure ?? null,
	};
	await page.goto(BOOKS);
	await passes(page, "Cetak buku dan daftar");

	const open = async (name: string) => {
		await page.getByRole("button", { name }).click();
		return page.getByRole("dialog", { name });
	};
	const make = async (ask: Locator, url: string) => {
		const sent = await printed(page, url, () =>
			ask.getByRole("button", { name: "Siapkan PDF" }).click(),
		);
		await expect(ask.getByRole("link", { name: "Buka PDF" })).toBeFocused();
		await ask.getByRole("button", { name: "Tutup" }).first().click();
		return sent;
	};

	// It shows numbers, so it asks for the password.
	const register = await open("Cetak buku induk");
	await expect(register).toContainText("Berisi NIK dan nomor KK lengkap.");
	await register.getByLabel("Warga").selectOption({
		label: `Seluruh Dusun ${rt.hamlet}`,
	});
	await register
		.getByRole("checkbox", { name: "Satu keluarga per halaman" })
		.check();
	expect((await analyzeAxe(page)).violations).toEqual([]);
	const url = getPrintResidentRegisterUrl();
	await requireSudoOnce(page, url);
	await register.getByRole("button", { name: "Siapkan PDF" }).click();
	const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });
	await sudo.getByLabel("Kata sandi").fill(ADMINISTRATORS.village.password);
	const sent = await printed(page, url, () =>
		sudo.getByLabel("Kata sandi").press("Enter"),
	);
	expect(sent).toEqual({
		scope: { kind: "hamlet", id: expect.any(String) },
		family_per_page: true,
		signed: { paper: "f4", ...signed },
	});
	await register.getByRole("button", { name: "Tutup" }).first().click();

	const mutations = await open("Cetak buku mutasi");
	await mutations.getByLabel("Kertas").selectOption("a4");
	expect(await make(mutations, getPrintMutationsUrl(month))).toEqual({
		paper: "a4",
		...signed,
	});
	const recap = await open("Cetak buku rekapitulasi");
	await expect(recap).toContainText("KONSEP");
	expect(await make(recap, getPrintRecapUrl(month))).toEqual({
		paper: "f4",
		...signed,
	});

	const stays = await open("Cetak buku penduduk sementara");
	await expect(stays.getByLabel("Tahun datang")).toHaveValue(month.slice(0, 4));
	await stays.getByLabel("Tahun datang").fill("2025");
	expect(await make(stays, getPrintStayRegisterUrl())).toEqual({
		year: 2025,
		signed: { paper: "f4", ...signed },
	});

	const list = await open("Cetak daftar periksa");
	await list
		.getByLabel("RT", { exact: true })
		.selectOption({ label: rt.label });
	expect(await make(list, getPrintCheckListUrl(rt.id))).toEqual({
		paper: "f4",
	});
	await page.getByRole("link", { name: "Buka Penduduk" }).click();
	await expect(page).toHaveURL(/\/kependudukan\/penduduk$/);
});

test("the state of a month is not cut off on a phone", async ({ page }) => {
	const api = await arrange(page.request);
	await locked(api);
	await page.setViewportSize({ width: 360, height: 800 });
	await page.goto(BOOKS);
	await page.getByRole("button", { name: "Cetak buku rekapitulasi" }).click();
	const month = page
		.getByRole("dialog", { name: "Cetak buku rekapitulasi" })
		.getByLabel("Bulan");
	// The longest month, with what is shown and with the other states.
	const tooWide = await month.evaluate((select: HTMLSelectElement) => {
		const style = getComputedStyle(select);
		const pen = document.createElement("canvas").getContext("2d");
		if (!pen) return ["no canvas"];
		pen.font = style.font;
		const room =
			select.clientWidth -
			Number.parseFloat(style.paddingLeft) -
			Number.parseFloat(style.paddingRight);
		const shown = select.selectedOptions[0]?.text ?? "";
		return [
			shown.replace(/^\S+ \d{4}/, "September 2026"),
			"September 2026 (belum ditutup)",
			"September 2026 (belum dikirim)",
		].filter((text) => pen.measureText(text).width > room);
	});
	expect(tooWide).toEqual([]);
});

test("without the numbers' Permission, their books are not offered", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await locked(api);
	await onlyReading(page);
	await page.goto(BOOKS);
	await expect(
		page.getByRole("button", { name: "Cetak buku mutasi" }),
	).toBeVisible();
	await expect(page.getByText("Buku induk penduduk")).toHaveCount(0);
	await expect(page.getByText("Buku penduduk sementara")).toHaveCount(0);
});

test("a User who may only read is not offered the undo of the lock", async ({
	page,
}) => {
	const api = await arrange(page.request);
	await locked(api);
	await onlyReading(page);
	await page.goto(MONTHS);
	await expect(page.getByRole("table")).toBeVisible();
	await expect(
		page.getByRole("button", { name: "Batalkan penguncian" }),
	).toHaveCount(0);
});

test("a list of months that does not come says so", async ({ page }) => {
	const api = await arrange(page.request);
	await locked(api);
	await page.route(`**${getListMonthsUrl()}`, (route) => route.abort());
	await page.goto(MONTHS);
	await expect(page.getByRole("alert")).toBeVisible();
	await page.goto(BOOKS);
	const book = page
		.getByRole("listitem")
		.filter({ hasText: "Buku mutasi penduduk" });
	await expect(book.getByRole("alert")).toContainText("gagal dimuat");
	await expect(
		page.getByRole("button", { name: "Cetak daftar periksa" }),
	).toBeVisible();
	await page.unroute(`**${getListMonthsUrl()}`);
	await book.getByRole("button", { name: "Coba lagi" }).click();
	await expect(
		page.getByRole("button", { name: "Cetak buku mutasi" }),
	).toBeVisible();
});

test("a half-filled event stays when a colleague undoes the lock", async ({
	page,
}) => {
	const api = await arrange(page.request);
	// A retry can find the event of the last test, and nothing undoes that.
	const { locked: isLocked, can_undo } = await statusOf(api);
	test.skip(isLocked && !can_undo, "the lock is final by now");
	const { family, lock } = await aColleague(api);
	await lock();
	await page.goto(
		`/admin/kependudukan/peristiwa/kelahiran?keluarga=${family.id}`,
	);
	const name = page.getByLabel("Nama", { exact: true });
	await expect(
		page.getByText(
			"hanya dapat dibatalkan dengan alasan. Penguncian data awal juga tidak dapat dibatalkan lagi.",
		),
	).toBeVisible();
	await name.fill("Rini");
	await unlocked(api);
	await comeBack(page);
	const undone = page.getByRole("alert").filter({
		hasText:
			"Penguncian baru saja dibatalkan orang lain. Isian ini tidak dapat disimpan lagi. Salin yang masih diperlukan, lalu buka Data awal.",
	});
	await expect(undone).toBeVisible();
	await expect(name).toHaveValue("Rini");
	await passes(page, "an event whose lock was undone");
	await undone.getByRole("link", { name: "Data awal" }).click();
	await page
		.getByRole("dialog", { name: "Perubahan belum disimpan" })
		.getByRole("button", { name: "Tinggalkan" })
		.click();
	await expect(page).toHaveURL(new RegExp(`${DATA}$`));
	await expect(menuOf(page)).toHaveText(["Data awal"]);
});

test("the first event makes the lock final", async ({ page }) => {
	const api = await arrange(page.request);
	const undo = page.getByRole("button", { name: "Batalkan penguncian" });
	const final = { locked: true, can_undo: false };
	// A retry can find the event of the earlier attempt, and nothing undoes that.
	const before = await statusOf(api);
	if (before.locked && !before.can_undo) {
		await page.goto(MONTHS);
		await expect(page.getByRole("table")).toBeVisible();
		await expect(undo).toHaveCount(0);
		return;
	}
	await unlocked(api);
	const rt = await anRt(api);
	const family = await aWholeFamily(api, rt.id, `Sutrisno ${tag()}`);
	await locked(api);
	await page.goto(MONTHS);
	await undo.click();
	await api.post(getRecordDeathUrl(), {
		header: {
			id: randomUUID(),
			happened_on: new Intl.DateTimeFormat("sv-SE", {
				timeZone: "Asia/Jakarta",
			}).format(new Date()),
		},
		resident: family.members[1]?.id,
		updated_at: family.updated_at,
	});
	// The dialog was open all the while.
	const ask = page.getByRole("dialog", { name: "Batalkan penguncian?" });
	await ask.getByRole("button", { name: "Batalkan penguncian" }).click();
	await expect(ask.getByRole("alert")).toHaveText(
		"Penguncian tidak dapat dibatalkan lagi karena sudah ada perubahan yang dicatat sesudahnya.",
	);
	await ask.getByRole("button", { name: "Tutup" }).first().click();
	await expect(undo).toHaveCount(0);
	expect(await statusOf(api)).toMatchObject(final);
});
