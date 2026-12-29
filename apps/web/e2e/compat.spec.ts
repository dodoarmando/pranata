import { expect, test } from "@playwright/test";
import { getGetMeUrl } from "../src/api/generated/auth/auth";
import { getPublishContentUrl } from "../src/api/generated/content/content";
import type {
	FamilyPage,
	PopulationStatus,
	ResidentPage,
	ResidentState,
	SessionInfo,
} from "../src/api/generated/model";
import { getCreateNewsPostUrl } from "../src/api/generated/news/news";
import {
	getGetPopulationStatusUrl,
	getSearchFamiliesUrl,
	getSearchResidentsUrl,
	getUpdateFamilyUrl,
} from "../src/api/generated/population/population";
import { redeem, signIn } from "./helpers/arrange";
import { doc, SEED } from "./seed/site-seed";
import {
	RESIDENT_USER,
	SEED_ADMIN_PASSWORD,
	SEED_ADMIN_USERNAME,
	siteSeed,
} from "./stack";

// Rollback one release (D-50). `just compat` starts the pod with this change's
// images, which migrate, seed and lock it (load/lock.sh), then swaps the api and web for the
// previous release's (stack.sh swap). That release must still serve the site
// and let an Administrator publish on the newer schema. Only `--project
// compat` runs this file; PRANATA_COMPAT_VERSION names the swapped release.

const PEOPLE = "/admin/kependudukan/penduduk";
const FAMILIES = "/admin/kependudukan/keluarga";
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

// D-71: only this change can lock the Baseline and record what follows. The
// previous release shows all of that and changes none of it: people who died or
// left, someone whose arrival was voided, and a Family nobody lives in any more.
test("a locked Baseline is read, and not changed, after a rollback", async ({
	page,
}) => {
	await signIn(page.request, SEED_ADMIN_USERNAME, SEED_ADMIN_PASSWORD);
	const read = async <T>(path: string): Promise<T> => {
		const answer = await page.request.get(path);
		expect(answer.status(), path).toBe(200);
		return (await answer.json()) as T;
	};
	const { csrf_token: csrf } = await read<SessionInfo>(getGetMeUrl());
	const search = async <T>(path: string, filter: object): Promise<T> => {
		const answer = await page.request.post(path, {
			headers: { "x-csrf-token": csrf },
			data: { filter, page: 1 },
		});
		expect(answer.status(), await answer.text()).toBe(200);
		return (await answer.json()) as T;
	};
	const status = await read<PopulationStatus>(getGetPopulationStatusUrl());
	expect(status.locked, "load/lock.sh ran").toBe(true);

	const failed: string[] = [];
	page.on("pageerror", (error) => failed.push(error.message));
	page.on("response", (answer) => {
		if (answer.status() >= 400) {
			failed.push(`${answer.status()} ${answer.url()}`);
		}
	});
	const opens = async (path: string, heading: string) => {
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
	await opens("/admin/kependudukan/data-awal", "Data awal");
	await opens("/admin/sistem/log-audit", "Log audit");

	const inState = async (state: ResidentState) =>
		(await search<ResidentPage>(getSearchResidentsUrl(), { state })).residents;
	const [died, left] = [await inState("died"), await inState("left")];
	expect([died.length, left.length]).toEqual([1, 3]);
	const { families } = await search<FamilyPage>(getSearchFamiliesUrl(), {});
	for (const { id, name, family } of [...died, ...left]) {
		await opens(`${PEOPLE}/${id}`, name);
		await opens(`${FAMILIES}/${family.id}`, "Keluarga");
	}
	for (const { id } of families) await opens(`${FAMILIES}/${id}`, "Keluarga");

	// Its form still opens at its address. What it sends is refused.
	const id = families[0]?.id ?? "";
	await page.goto(`${FAMILIES}/${id}/ubah`);
	await page.getByLabel("Alamat").fill("Jl. Rilis Lama 1");
	const saved = page.waitForResponse(
		(answer) =>
			answer.request().method() === "PUT" &&
			answer.url().endsWith(getUpdateFamilyUrl(id)),
	);
	await page.getByRole("button", { name: "Simpan", exact: true }).click();
	const refused = await saved;
	expect(refused.status()).toBe(409);
	expect(((await refused.json()) as { code: string }).code).toBe(
		"population_locked",
	);
	await expect(page.getByText("Data awal sudah dikunci")).toBeVisible();
});
