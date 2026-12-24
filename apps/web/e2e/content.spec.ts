import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import {
	getDeleteCategoryUrl,
	getListCategoriesUrl,
} from "../src/api/generated/categories/categories";
import {
	getDeleteContentUrl,
	getListContentUrl,
} from "../src/api/generated/content/content";
import type {
	Category,
	ContentList,
	NewsPost,
} from "../src/api/generated/model";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	type Api,
	aNewsPost,
	anAsset,
	arrange,
	aSignedInUser,
	publish,
	sessionApi,
	sessionFile,
	submit,
	tag,
} from "./helpers/arrange";
import { SEED } from "./seed/site-seed";

// The shared content screens and the News Post editor (R1-C Task 8).
const LIST = "/admin/situs/berita";
const NEW = "/admin/situs/berita/baru";
const EDITOR = /\/admin\/situs\/berita\/[0-9a-f-]{36}$/;
const PHOTO = resolve(import.meta.dirname, "fixtures/gps-photo.jpg");
const PHONE = { width: 390, height: 844 };
const DESKTOP = { width: 1280, height: 800 };

// Every test starts signed in as the content Administrator (auth.setup.ts), a
// publisher, and names what it writes, so none depends on another.
test.use({ viewport: DESKTOP, storageState: sessionFile("content") });

async function aCover(api: Api): Promise<string> {
	const asset = await anAsset(api, "image", {
		name: "gps-photo.jpg",
		mimeType: "image/jpeg",
		buffer: readFileSync(PHOTO),
	});
	return asset.id;
}

// A News Post by the shared writer, with a cover, waiting for a publisher.
async function aSubmittedPost(title: string): Promise<NewsPost> {
	const writer = await sessionApi("writer");
	const draft = await aNewsPost(writer, title, {
		coverId: await aCover(writer),
		caption: "Sawah Dusun Satu",
	});
	const post = await submit<NewsPost>(writer, draft);
	await writer.context.dispose();
	return post;
}

// Writes a News Post on the editor and saves or publishes it.
async function writePost(
	page: Page,
	title: string,
	button: "Simpan draf" | "Terbitkan",
) {
	await page.goto(NEW);
	await page.getByLabel("Judul", { exact: true }).fill(title);
	await page.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
	await page.getByRole("button", { name: button }).click();
	await expect(page).toHaveURL(EDITOR);
}

test.describe("news posts", () => {
	// The suffix of the Category and the post the running test adds; removed
	// after it, also when it failed. There may be only 30 Categories.
	let added = "";
	test.afterEach(async ({ page }) => {
		if (!added) return;
		const api = await arrange(page.request);
		const { items } = await api.get<ContentList>(
			getListContentUrl({ kind: "news_post", q: added }),
		);
		await api.sudo(ADMINISTRATORS.content.password);
		for (const item of items) await api.delete(getDeleteContentUrl(item.id));
		const categories = await api.get<Category[]>(getListCategoriesUrl());
		for (const category of categories.filter((c) => c.name.endsWith(added))) {
			await api.delete(getDeleteCategoryUrl(category.id));
		}
		added = "";
	});

	test("contributor writes and submits on a phone", async ({ browser }) => {
		const context = await browser.newContext({
			storageState: sessionFile("writer"),
			viewport: PHONE,
		});
		const writer = await context.newPage();
		await writer.goto(NEW);
		await writer
			.getByLabel("Judul", { exact: true })
			.fill(`Panen raya padi ${tag()}`);
		await writer
			.getByRole("textbox", { name: "Isi" })
			.fill("Warga memulai panen raya hari ini.");
		await writer.locator('input[type="file"]').first().setInputFiles(PHOTO);
		await expect(writer.getByAltText("Foto sampul saat ini")).toBeVisible();
		await writer.getByLabel("Keterangan foto").fill("Sawah Dusun Satu");

		// One step: the post is created and submitted, then opened.
		await writer.getByRole("button", { name: "Ajukan" }).click();
		await expect(writer).toHaveURL(EDITOR);
		await expect(writer.getByText("Diajukan", { exact: true })).toBeVisible();
		await expect(writer.getByRole("button", { name: "Terbitkan" })).toHaveCount(
			0,
		);
		await context.close();
	});

	test("publisher publishes and the public api shows it", async ({ page }) => {
		const title = `Panen raya padi ${tag()}`;
		const post = await aSubmittedPost(title);
		await page.goto(LIST);
		await page.getByRole("link", { name: title }).click();
		await expect(page).toHaveURL(`${LIST}/${post.id}`);
		await page.getByRole("button", { name: "Terbitkan" }).click();
		const address = page.getByText(/^Alamat: \/berita\//);
		await expect(address).toBeVisible();
		const slug = ((await address.textContent()) ?? "").replace(
			"Alamat: /berita/",
			"",
		);

		const response = await page.request.get(`/api/public/news/${slug}`);
		expect(response.ok()).toBeTruthy();
		const body = (await response.json()) as { result: string };
		expect(body.result).toBe("found");
	});

	test("deleting a published post asks for sudo", async ({
		browser,
		request,
	}) => {
		const title = `Panen raya padi ${tag()}`;
		const admin = await arrange(request);
		const post = await aSubmittedPost(title);
		await publish(admin, post);
		// A publisher of the test's own: it confirms Sudo Mode on its session.
		const context = await browser.newContext({
			storageState: ANONYMOUS,
			viewport: DESKTOP,
		});
		const password = await aSignedInUser(
			context.request,
			admin,
			ADMINISTRATORS.content.password,
			["content.write", "content.publish"],
		);
		const page = await context.newPage();
		await page.goto(`${LIST}/${post.id}`);
		// Signing in opened Sudo Mode for ten minutes: have the API answer as if
		// it had closed, once.
		await page.route(
			/\/api\/admin\/content\/[0-9a-f-]{36}$/,
			(route) =>
				route.request().method() === "DELETE"
					? route.fulfill({
							status: 403,
							contentType: "application/problem+json",
							body: JSON.stringify({
								type: "about:blank",
								title: "Forbidden",
								status: 403,
								code: "sudo_required",
							}),
						})
					: route.fallback(),
			{ times: 1 },
		);
		await page.getByRole("button", { name: "Tindakan lain" }).click();
		await page.getByRole("menuitem", { name: "Hapus" }).click();
		await page
			.getByRole("dialog", { name: `Hapus ${title}?` })
			.getByRole("button", { name: "Hapus", exact: true })
			.click();

		const sudo = page.getByRole("dialog", { name: "Konfirmasi kata sandi" });
		await expect(sudo).toBeVisible();
		await sudo.getByLabel("Kata sandi").fill(password);
		await sudo.getByRole("button", { name: "Konfirmasi" }).click();

		await expect(page).toHaveURL(LIST);
		// The list is loaded before the post is said to be gone from it.
		await expect(page.getByRole("row").nth(1)).toBeVisible();
		await expect(page.getByRole("link", { name: title })).toHaveCount(0);
		await context.close();
	});

	test("a list action does not leave the editor on stale data", async ({
		page,
	}) => {
		const title = `Jadwal ronda malam ${tag()}`;
		await writePost(page, title, "Simpan draf");
		await expect(page.getByText("Draf tersimpan ·")).toBeVisible();

		// Publish from the list's row menu, then reopen the cached post.
		await page.goto(LIST);
		await page.getByRole("button", { name: `Menu ${title}` }).click();
		await page.getByRole("menuitem", { name: "Terbitkan" }).click();
		await expect(page.getByText("Berita diterbitkan.")).toBeVisible();
		await page.getByRole("link", { name: title }).click();
		await expect(page.getByText(/^Alamat: \/berita\//)).toBeVisible();

		await page.getByRole("button", { name: "Tarik dari situs" }).click();
		await expect(
			page.getByText("Berita ditarik dari situs dan kembali menjadi draf."),
		).toBeVisible();
		await expect(page.getByText("Draf", { exact: true })).toBeVisible();
	});

	test("a publisher publishes a new post in one step", async ({ page }) => {
		await writePost(page, `Pembagian pupuk ${tag()}`, "Terbitkan");
		await expect(page.getByText(/^Alamat: \/berita\//)).toBeVisible();
	});

	test("categories are managed from the editor", async ({ page }) => {
		const suffix = tag();
		added = suffix;
		const category = `Perikanan ${suffix}`;
		const title = `Bibit unggul dibagikan ${suffix}`;
		await page.goto(NEW);
		await page.getByRole("button", { name: "Kelola kategori" }).click();
		const dialog = page.getByRole("dialog", {
			name: "Kelola kategori",
		});
		await dialog.getByLabel("Nama kategori baru").fill(category);
		await dialog.getByRole("button", { name: "Tambah kategori" }).click();
		await expect(dialog.getByText(category, { exact: true })).toBeVisible();
		await dialog.getByRole("button", { name: "Tutup" }).first().click();
		await expect(dialog).toBeHidden();

		await page.getByLabel("Kategori berita").click();
		await page.getByRole("option", { name: category }).click();
		await page.getByLabel("Judul", { exact: true }).fill(title);
		await page.getByRole("button", { name: "Simpan draf" }).click();
		await expect(page).toHaveURL(EDITOR);

		await page.reload();
		await expect(page.getByLabel("Kategori berita")).toContainText(category);
		await page.goto(LIST);
		await expect(
			page.getByRole("row", { name: new RegExp(title) }),
		).toContainText(category);
	});

	for (const [name, size] of [
		["desktop", DESKTOP],
		["phone", PHONE],
	] as const) {
		test(`the list and the editor have no axe violations on a ${name}`, async ({
			page,
		}) => {
			const title = `Bibit unggul dibagikan ${tag()}`;
			const api = await arrange(page.request);
			const categories = await api.get<Category[]>(getListCategoriesUrl());
			await aNewsPost(api, title, {
				categoryId: categories.find((c) => c.name === SEED.category)?.id,
			});
			await page.setViewportSize(size);
			await page.goto(LIST);
			await expect(
				page.getByRole("heading", { name: "Berita", level: 1 }),
			).toBeVisible();
			// A table on a desktop, a list on a phone.
			await expect(
				page.locator("#konten :is(tr, li)").filter({ hasText: title }),
			).toContainText(SEED.category);
			expect((await analyzeAxe(page)).violations).toEqual([]);

			await page.getByRole("link", { name: title }).click();
			await expect(page.getByLabel("Judul", { exact: true })).toBeVisible();
			expect((await analyzeAxe(page)).violations).toEqual([]);
		});
	}

	test("a tab change asks for the first page of the new tab only", async ({
		page,
	}) => {
		// A list long enough for two pages, without writing twenty posts.
		const asked: string[] = [];
		await page.route(
			(url) => url.pathname === "/api/admin/content",
			(route) => {
				const query = new URL(route.request().url()).searchParams;
				asked.push(`${query.get("status") ?? "all"}:${query.get("page")}`);
				return route.fulfill({
					json: {
						items: [],
						total: 45,
						counts: { draft: 45, submitted: 0, published: 0 },
					},
				});
			},
		);
		await page.goto(LIST);
		await page.getByRole("button", { name: "Berikutnya" }).click();
		await expect(page.getByText("Halaman 2 dari 3")).toBeVisible();
		await page.getByRole("tab", { name: /^Draf/ }).click();
		await expect(page.getByText("Halaman 1 dari 3")).toBeVisible();
		await expect.poll(() => asked).toContain("draft:1");
		expect(asked.filter((list) => list.startsWith("draft:"))).toEqual([
			"draft:1",
		]);

		// Back on the first tab, the list starts again as well.
		await page.getByRole("button", { name: "Berikutnya" }).click();
		await expect(page.getByText("Halaman 2 dari 3")).toBeVisible();
		await page.getByRole("tab", { name: /^Semua/ }).click();
		await expect(page.getByText("Halaman 1 dari 3")).toBeVisible();
	});

	test("switching tabs by link updates the list", async ({ page }) => {
		const suffix = tag();
		const draft = `Rapat karang taruna ${suffix}`;
		const published = `Jalan dusun diperbaiki ${suffix}`;
		await writePost(page, draft, "Simpan draf");
		await writePost(page, published, "Terbitkan");

		const all = page.getByRole("tab", { name: /^Semua/ });
		const drafts = page.getByRole("tab", { name: /^Draf/ });
		const draftRow = page.getByRole("link", { name: draft });
		const publishedRow = page.getByRole("link", { name: published });
		await page.goto(LIST);
		await expect(publishedRow).toBeVisible();
		await drafts.click();
		await expect(page).toHaveURL(/\/berita\?tab=draft$/);
		await expect(draftRow).toBeVisible();
		await expect(publishedRow).toHaveCount(0);

		// The menu's link to the same list carries no tab.
		await page.getByRole("link", { name: "Berita", exact: true }).click();
		await expect(all).toHaveAttribute("aria-selected", "true");
		await expect(publishedRow).toBeVisible();

		await page.goBack();
		await expect(drafts).toHaveAttribute("aria-selected", "true");
		await expect(draftRow).toBeVisible();
		await expect(publishedRow).toHaveCount(0);
	});

	test("the publication bar menu on a phone works and has no axe violations", async ({
		page,
	}) => {
		await page.setViewportSize(PHONE);
		await page.goto(NEW);
		await page
			.getByLabel("Judul", { exact: true })
			.fill(`Kerja bakti bulan ini ${tag()}`);
		await page
			.getByRole("textbox", { name: "Isi" })
			.fill("Warga membersihkan parit.");

		const more = page.getByRole("button", { name: "Tindakan lain" });
		const menu = page.getByRole("menu");
		// Playwright may scroll while the editor still lays itself out, and axe
		// counts a toolbar button half under the top bar as too small a target.
		// Both checks therefore look at the page from its top.
		const toTop = () => page.evaluate(() => window.scrollTo(0, 0));
		await more.click();
		await expect(menu.getByRole("menuitem", { name: "Ajukan" })).toBeVisible();
		await toTop();
		expect((await analyzeAxe(page)).violations).toEqual([]);
		await menu.getByRole("menuitem", { name: "Simpan draf" }).click();
		await expect(page).toHaveURL(EDITOR);
		await expect(page.getByText("Draf tersimpan ·")).toBeVisible();

		// The saved post's menu, with Hapus.
		await more.click();
		await expect(menu.getByRole("menuitem", { name: "Hapus" })).toBeVisible();
		await toTop();
		expect((await analyzeAxe(page)).violations).toEqual([]);
		await page.keyboard.press("Escape");
		await expect(menu).toHaveCount(0);
	});
});
