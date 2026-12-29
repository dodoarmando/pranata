import { expect, test } from "@playwright/test";
import { changeDay } from "../seed/changes";
import { getGetMeUrl } from "../src/api/generated/auth/auth";
import { getPublishContentUrl } from "../src/api/generated/content/content";
import type {
	ChangePage,
	DeathInput,
	FamilyDetail,
	FamilyPage,
	MonthDetail,
	MonthLine,
	PopulationStatus,
	ResidentPage,
	ResidentState,
	VoidInput,
} from "../src/api/generated/model";
import { getCreateNewsPostUrl } from "../src/api/generated/news/news";
import {
	getGetFamilyUrl,
	getGetMonthUrl,
	getGetPopulationStatusUrl,
	getListChangesUrl,
	getListMonthsUrl,
	getPrintMutationsUrl,
	getPrintRecapUrl,
	getRecordDeathUrl,
	getSearchFamiliesUrl,
	getSearchResidentsUrl,
	getVoidChangeUrl,
} from "../src/api/generated/population/population";
import { arrange, redeem, signIn, tag } from "./helpers/arrange";
import { printed } from "./helpers/pages";
import { doc, SEED } from "./seed/site-seed";
import {
	RESIDENT_USER,
	SEED_ADMIN_PASSWORD,
	SEED_ADMIN_USERNAME,
	siteSeed,
} from "./stack";

// Rollback one release (D-50). `just compat` starts the pod with this change's
// images, which migrate, seed and lock it (load/lock.sh), then swaps the api and
// web for the previous release's (stack.sh swap). That release must still serve
// the site and let an Administrator publish on the newer schema. Only `--project
// compat` runs this file; PRANATA_COMPAT_VERSION names the swapped release.

const PEOPLE = "/admin/kependudukan/penduduk";
const FAMILIES = "/admin/kependudukan/keluarga";
const CHANGES = "/admin/kependudukan/peristiwa";
const MONTHS = "/admin/kependudukan/rekap";
const POST = {
	title: "Rilis sebelumnya tetap menerbitkan berita",
	paragraph: "Berita ini diterbitkan oleh rilis sebelumnya di skema baru.",
};

test("previous release runs on the new schema", async ({ page, request }) => {
	const version = process.env.PRANATA_COMPAT_VERSION;
	expect(version, "PRANATA_COMPAT_VERSION (set by just compat)").toBeTruthy();

	const health = await request.get("/api/healthz");
	expect(health.status()).toBe(200);
	expect(((await health.json()) as { version: string }).version).toBe(version);

	await page.goto("/");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		SEED.hero.heading,
	);

	const news = await request.get(`/berita/${siteSeed().newsSlug}`);
	expect(news.status()).toBe(200);

	await page.goto("/masuk");
	await page.getByLabel("Nama pengguna").fill(SEED_ADMIN_USERNAME);
	await page
		.getByLabel("Kata sandi", { exact: true })
		.fill(SEED_ADMIN_PASSWORD);
	await page.getByRole("button", { name: "Masuk", exact: true }).click();
	await expect(page).toHaveURL(/\/admin$/);

	// The browser's session, over the admin API.
	const me = await page.request.get("/api/auth/me");
	expect(me.status()).toBe(200);
	const { csrf_token: csrf } = (await me.json()) as { csrf_token: string };
	const headers = { "x-csrf-token": csrf };

	const created = await page.request.post(getCreateNewsPostUrl(), {
		headers,
		data: { title: POST.title, body: doc(POST.paragraph) },
	});
	expect(created.ok(), await created.text()).toBeTruthy();
	const draft = (await created.json()) as { id: string; updated_at: string };

	const published = await page.request.post(getPublishContentUrl(draft.id), {
		headers,
		data: { updated_at: draft.updated_at },
	});
	expect(published.ok(), await published.text()).toBeTruthy();
	const { slug } = (await published.json()) as { slug?: string | null };
	expect(slug).toBeTruthy();

	await page.goto(`/berita/${slug}`);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(POST.title);
	await expect(page.getByText(POST.paragraph)).toBeVisible();
});

// D-71: this change's Permissions are unknown to the previous release, which
// has to ignore them instead of locking the whole Role out.
test("a Role with population Permissions survives a rollback", async ({
	request,
}) => {
	const { username, password } = RESIDENT_USER;
	const redeemed = await redeem(request, siteSeed().residentUserLink, password);
	// 410: the link is used, so the try before this one set the password.
	expect([204, 410], await redeemed.text()).toContain(redeemed.status());
	await signIn(request, username, password);
	const me = await request.get(getGetMeUrl());
	expect(me.status(), await me.text()).toBe(200);
});

// D-71: this change's images recorded everything that lies on the locked
// Baseline. The previous release shows it, prints the books of the open month
// from it, and still corrects, records and voids on the newer schema.
//
// It describes the release before this one. When a release changes what stands
// here, this fails on the first commit after it: see docs/release.md.
test("a locked Baseline is read, and written, after a rollback", async ({
	page,
}) => {
	await signIn(page.request, SEED_ADMIN_USERNAME, SEED_ADMIN_PASSWORD);
	const api = await arrange(page.request);
	const status = await page.request.get(getGetPopulationStatusUrl());
	const { locked, first_month } = (await status.json()) as PopulationStatus;
	expect(locked, "load/lock.sh ran").toBe(true);
	if (!first_month) throw new Error("compat: no first month");
	const [newest] = await api.get<MonthLine[]>(getListMonthsUrl());
	const month = newest?.month.slice(0, 7) ?? "";

	const failed: string[] = [];
	page.on("pageerror", (error) => failed.push(error.message));
	page.on("response", (answer) => {
		if (answer.status() >= 400) {
			failed.push(`${answer.status()} ${answer.url()}`);
		}
	});
	const opens = async (path: string, heading: string | RegExp) => {
		await page.goto(path);
		await expect(page.getByRole("heading", { level: 1 }), path).toContainText(
			heading,
		);
		await page.waitForLoadState("networkidle");
		await expect(page.locator('[data-slot="skeleton"]'), path).toHaveCount(0);
		await expect(page.getByRole("main").getByRole("alert"), path).toHaveCount(
			0,
		);
		expect(failed, path).toEqual([]);
	};
	await opens("/admin", "Selamat datang");
	await opens(PEOPLE, "Penduduk");
	await opens(FAMILIES, "Keluarga");
	await opens(CHANGES, "Peristiwa");
	await opens("/admin/kependudukan/sementara", "Penduduk sementara");
	await opens(MONTHS, "Rekap bulanan");
	await opens(`${MONTHS}/${month}`, /./);
	await opens("/admin/kependudukan/cetak", "Cetak buku dan daftar");
	await opens("/admin/sistem/log-audit", "Log audit");

	// Both books of the open month.
	await page.goto(`${MONTHS}/${month}`);
	for (const [book, url] of [
		["Cetak buku rekapitulasi", getPrintRecapUrl(month)],
		["Cetak buku mutasi", getPrintMutationsUrl(month)],
	] as const) {
		await page.getByRole("button", { name: book }).click();
		const ask = page.getByRole("dialog", { name: book });
		await printed(page, url, () =>
			ask.getByRole("button", { name: "Siapkan PDF" }).click(),
		);
		await ask.getByRole("button", { name: "Tutup" }).first().click();
	}

	const inState = async (state: ResidentState) =>
		(
			await api.post<ResidentPage>(getSearchResidentsUrl(), {
				filter: { state },
				page: 1,
			})
		).residents;
	const [died, left] = [await inState("died"), await inState("left")];
	expect([died.length, left.length]).toEqual([1, 2]);
	for (const { id, name, family } of [...died, ...left]) {
		await opens(`${PEOPLE}/${id}`, name);
		await opens(`${FAMILIES}/${family.id}`, "Keluarga");
	}
	const { families } = await api.post<FamilyPage>(getSearchFamiliesUrl(), {
		filter: {},
		page: 1,
	});
	for (const { id } of families) await opens(`${FAMILIES}/${id}`, "Keluarga");
	const { changes } = await api.post<ChangePage>(getListChangesUrl(), {
		filter: {},
		page: 1,
	});
	expect(changes.length).toBeGreaterThan(0);
	for (const { id } of changes) await opens(`${CHANGES}/${id}`, /./);

	// A correction, in the form.
	const details = await Promise.all(
		families.map(({ id }) => api.get<FamilyDetail>(getGetFamilyUrl(id))),
	);
	const others = ({ members }: FamilyDetail) =>
		members.filter(
			({ relationship, state }) =>
				relationship !== "head" && state === "active",
		);
	const family = details.find((one) => others(one).length > 0);
	if (!family) throw new Error("compat: no Family with a second member");
	const address = `Jl. Rilis Lama ${tag()}`;
	await page.goto(`${FAMILIES}/${family.id}/ubah`);
	await page.getByLabel("Alamat").fill(address);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	await expect(page).toHaveURL(new RegExp(`/keluarga/${family.id}$`));
	await expect(page.getByText(address)).toBeVisible();
	expect(failed).toEqual([]);

	// A death and its void, after which the month counts what it did before.
	const recap = () => api.get<MonthDetail>(getGetMonthUrl(month));
	const before = await recap();
	expect(before.difference).toBeNull();
	const saved = await api.get<FamilyDetail>(getGetFamilyUrl(family.id));
	const [member] = others(saved);
	const death: DeathInput = {
		header: {
			id: crypto.randomUUID(),
			happened_on: changeDay(
				new Date(status.headers().date ?? ""),
				first_month,
			),
		},
		resident: member?.id ?? "",
		updated_at: saved.updated_at,
	};
	await api.post(getRecordDeathUrl(), death);
	const after = await recap();
	expect(after.difference).toBeNull();
	expect(after.total).not.toEqual(before.total);
	const mistake: VoidInput = { reason: "Uji mundur versi" };
	await api.post(getVoidChangeUrl(death.header.id), mistake);
	expect(await recap()).toEqual(before);
});
