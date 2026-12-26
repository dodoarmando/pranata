import { expect, test } from "@playwright/test";
import { getGetMeUrl } from "../src/api/generated/auth/auth";
import { getPublishContentUrl } from "../src/api/generated/content/content";
import { getCreateNewsPostUrl } from "../src/api/generated/news/news";
import { redeem, signIn } from "./helpers/arrange";
import { doc, SEED } from "./seed/site-seed";
import {
	RESIDENT_USER,
	SEED_ADMIN_PASSWORD,
	SEED_ADMIN_USERNAME,
	siteSeed,
} from "./stack";

// Rollback one release (D-50). `just compat` starts the pod with this change's
// images, which migrate and seed it, then swaps the api and web for the
// previous release's (stack.sh swap). That release must still serve the site
// and let an Administrator publish on the newer schema. Only `--project
// compat` runs this file; PRANATA_COMPAT_VERSION names the swapped release.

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
