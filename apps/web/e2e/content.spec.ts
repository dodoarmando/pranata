import { resolve } from "node:path";
import {
	type Browser,
	type BrowserContext,
	expect,
	type Page,
	test,
} from "@playwright/test";
import { analyzeAxe } from "./axe";
import { createContributor } from "./helpers/contributor";
import {
	WEBSITE_ADMIN_PASSWORD,
	WEBSITE_ADMIN_USERNAME,
	websiteAdminAccessLink,
} from "./stack";

// The shared content screens and the News Post editor (R1-C Task 8). The
// Administrator ("situs") and the contributor sign in once, in beforeAll.
const LIST = "/admin/situs/berita";
const NEW = "/admin/situs/berita/baru";
const PHOTO = resolve(import.meta.dirname, "fixtures/gps-photo.jpg");
const TITLE = "Panen raya padi di Dusun Satu";
const PHONE = { width: 390, height: 844 };
const DESKTOP = { width: 1280, height: 800 };

test.describe.configure({ mode: "serial" });

async function open(browser: Browser, viewport: typeof PHONE) {
	return browser.newContext({ ignoreHTTPSErrors: true, viewport });
}

test.describe("news posts", () => {
	let adminContext: BrowserContext;
	let admin: Page;
	let contributorContext: BrowserContext;
	let contributor: Page;
	let postUrl = "";

	test.beforeAll(async ({ browser }) => {
		adminContext = await open(browser, DESKTOP);
		admin = await adminContext.newPage();
		await admin.goto(`/akses${new URL(websiteAdminAccessLink()).hash}`);
		await admin.getByLabel("Kata sandi baru").fill(WEBSITE_ADMIN_PASSWORD);
		await admin.getByLabel("Ulangi kata sandi").fill(WEBSITE_ADMIN_PASSWORD);
		await admin.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(admin).toHaveURL(/\/masuk$/);
		await admin.getByLabel("Nama pengguna").fill(WEBSITE_ADMIN_USERNAME);
		await admin
			.getByLabel("Kata sandi", { exact: true })
			.fill(WEBSITE_ADMIN_PASSWORD);
		await admin.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(admin).toHaveURL(/\/admin$/);

		const account = await createContributor(admin.request, {
			username: "kontributor",
			permissions: ["content.write"],
		});
		contributorContext = await open(browser, PHONE);
		contributor = await contributorContext.newPage();
		const login = await contributor.request.post("/api/auth/login", {
			data: { username: account.username, password: account.password },
		});
		expect(login.ok()).toBeTruthy();
	});

	test.afterAll(async () => {
		await adminContext.close();
		await contributorContext.close();
	});

	test("contributor writes and submits on a phone", async () => {
		await contributor.goto(NEW);
		await contributor.getByLabel("Judul", { exact: true }).fill(TITLE);
		await contributor
			.getByRole("textbox", { name: "Isi" })
			.fill("Warga memulai panen raya hari ini.");
		await contributor
			.locator('input[type="file"]')
			.first()
			.setInputFiles(PHOTO);
		await expect(
			contributor.getByAltText("Foto sampul saat ini"),
		).toBeVisible();
		await contributor.getByLabel("Keterangan foto").fill("Sawah Dusun Satu");

		// One step: the post is created and submitted, then opened.
		await contributor.getByRole("button", { name: "Ajukan" }).click();
		await expect(contributor).toHaveURL(
			/\/admin\/situs\/berita\/[0-9a-f-]{36}$/,
		);
		postUrl = contributor.url();
		await expect(
			contributor.getByText("Diajukan", { exact: true }),
		).toBeVisible();
		await expect(
			contributor.getByRole("button", { name: "Terbitkan" }),
		).toHaveCount(0);
	});

	test("publisher publishes and the public api shows it", async () => {
		await admin.goto(LIST);
		await admin.getByRole("link", { name: TITLE }).click();
		await expect(admin).toHaveURL(postUrl);
		await admin.getByRole("button", { name: "Terbitkan" }).click();
		const address = admin.getByText(/^Alamat: \/berita\//);
		await expect(address).toBeVisible();
		const slug = ((await address.textContent()) ?? "").replace(
			"Alamat: /berita/",
			"",
		);

		const response = await admin.request.get(`/api/public/news/${slug}`);
		expect(response.ok()).toBeTruthy();
		const body = (await response.json()) as { result: string };
		expect(body.result).toBe("found");
	});

	test("deleting a published post asks for sudo", async () => {
		await admin.goto(postUrl);
		// Signing in opened Sudo Mode for ten minutes: have the API answer as if
		// it had closed, once.
		await admin.route(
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
		await admin.getByRole("button", { name: "Tindakan lain" }).click();
		await admin.getByRole("menuitem", { name: "Hapus" }).click();
		await admin
			.getByRole("dialog", { name: `Hapus ${TITLE}?` })
			.getByRole("button", { name: "Hapus", exact: true })
			.click();

		const sudo = admin.getByRole("dialog", { name: "Konfirmasi kata sandi" });
		await expect(sudo).toBeVisible();
		await sudo.getByLabel("Kata sandi").fill(WEBSITE_ADMIN_PASSWORD);
		await sudo.getByRole("button", { name: "Konfirmasi" }).click();

		await expect(admin).toHaveURL(LIST);
		await expect(admin.getByRole("link", { name: TITLE })).toHaveCount(0);
	});

	test("a list action does not leave the editor on stale data", async () => {
		await admin.goto(NEW);
		await admin.getByLabel("Judul", { exact: true }).fill("Jadwal ronda malam");
		await admin
			.getByRole("textbox", { name: "Isi" })
			.fill("Ronda dimulai pukul 21.00.");
		await admin.getByRole("button", { name: "Simpan draf" }).click();
		await expect(admin).toHaveURL(/\/admin\/situs\/berita\/[0-9a-f-]{36}$/);
		await expect(admin.getByText("Draf tersimpan ·")).toBeVisible();

		// Publish from the list's row menu, then reopen the cached post.
		await admin.goto(LIST);
		await admin
			.getByRole("button", { name: "Menu Jadwal ronda malam" })
			.click();
		await admin.getByRole("menuitem", { name: "Terbitkan" }).click();
		await expect(admin.getByText("Berita diterbitkan.")).toBeVisible();
		await admin.getByRole("link", { name: "Jadwal ronda malam" }).click();
		await expect(admin.getByText(/^Alamat: \/berita\//)).toBeVisible();

		await admin.getByRole("button", { name: "Batalkan terbit" }).click();
		await expect(admin.getByText("Berita kembali menjadi draf.")).toBeVisible();
		await expect(admin.getByText("Draf", { exact: true })).toBeVisible();
	});

	test("a publisher publishes a new post in one step", async () => {
		await admin.goto(NEW);
		await admin.getByLabel("Judul", { exact: true }).fill("Pembagian pupuk");
		await admin
			.getByRole("textbox", { name: "Isi" })
			.fill("Pupuk dibagikan hari Senin.");
		await admin.getByRole("button", { name: "Terbitkan" }).click();
		await expect(admin).toHaveURL(/\/admin\/situs\/berita\/[0-9a-f-]{36}$/);
		await expect(admin.getByText(/^Alamat: \/berita\//)).toBeVisible();
	});

	test("categories are managed from the editor", async () => {
		await admin.goto(NEW);
		await admin.getByRole("button", { name: "Kelola kategori" }).click();
		const dialog = admin.getByRole("dialog", {
			name: "Kelola kategori",
		});
		await dialog.getByLabel("Nama kategori baru").fill("Pertanian");
		await dialog.getByRole("button", { name: "Tambah kategori" }).click();
		await expect(dialog.getByText("Pertanian", { exact: true })).toBeVisible();
		await dialog.getByRole("button", { name: "Tutup" }).first().click();
		await expect(dialog).toBeHidden();

		await admin.getByLabel("Kategori berita").click();
		await admin.getByRole("option", { name: "Pertanian" }).click();
		await admin
			.getByLabel("Judul", { exact: true })
			.fill("Bibit unggul dibagikan");
		await admin.getByRole("button", { name: "Simpan draf" }).click();
		await expect(admin).toHaveURL(/\/admin\/situs\/berita\/[0-9a-f-]{36}$/);

		await admin.reload();
		await expect(admin.getByLabel("Kategori berita")).toContainText(
			"Pertanian",
		);
		await admin.goto(LIST);
		await expect(
			admin.getByRole("row", { name: /Bibit unggul dibagikan/ }),
		).toContainText("Pertanian");
	});

	for (const [name, size] of [
		["desktop", DESKTOP],
		["phone", PHONE],
	] as const) {
		test(`the list and the editor have no axe violations on a ${name}`, async () => {
			await admin.setViewportSize(size);
			await admin.goto(LIST);
			await expect(
				admin.getByRole("heading", { name: "Berita", level: 2 }),
			).toBeVisible();
			await expect(
				admin.getByRole("row", { name: /Bibit unggul/ }),
			).toBeVisible();
			expect((await analyzeAxe(admin)).violations).toEqual([]);

			await admin.getByRole("link", { name: "Bibit unggul dibagikan" }).click();
			await expect(admin.getByLabel("Judul", { exact: true })).toBeVisible();
			expect((await analyzeAxe(admin)).violations).toEqual([]);
			await admin.setViewportSize(DESKTOP);
		});
	}

	// Writes a News Post of the test's own and saves or publishes it.
	async function writePost(title: string, button: "Simpan draf" | "Terbitkan") {
		await admin.goto(NEW);
		await admin.getByLabel("Judul", { exact: true }).fill(title);
		await admin.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
		await admin.getByRole("button", { name: button }).click();
		await expect(admin).toHaveURL(/\/admin\/situs\/berita\/[0-9a-f-]{36}$/);
	}

	test("switching tabs by link updates the list", async () => {
		const draft = "Rapat karang taruna";
		const published = "Jalan dusun diperbaiki";
		await writePost(draft, "Simpan draf");
		await writePost(published, "Terbitkan");

		const all = admin.getByRole("tab", { name: /^Semua/ });
		const drafts = admin.getByRole("tab", { name: /^Draf/ });
		const draftRow = admin.getByRole("link", { name: draft });
		const publishedRow = admin.getByRole("link", { name: published });
		await admin.goto(LIST);
		await expect(publishedRow).toBeVisible();
		await drafts.click();
		await expect(admin).toHaveURL(/\/berita\?tab=draft$/);
		await expect(draftRow).toBeVisible();
		await expect(publishedRow).toHaveCount(0);

		// The menu's link to the same list carries no tab.
		await admin.getByRole("link", { name: "Berita", exact: true }).click();
		await expect(all).toHaveAttribute("aria-selected", "true");
		await expect(publishedRow).toBeVisible();

		await admin.goBack();
		await expect(drafts).toHaveAttribute("aria-selected", "true");
		await expect(draftRow).toBeVisible();
		await expect(publishedRow).toHaveCount(0);
	});

	test("the publication bar menu on a phone works and has no axe violations", async () => {
		await admin.setViewportSize(PHONE);
		try {
			await admin.goto(NEW);
			await admin
				.getByLabel("Judul", { exact: true })
				.fill("Kerja bakti bulan ini");
			await admin
				.getByRole("textbox", { name: "Isi" })
				.fill("Warga membersihkan parit.");

			const more = admin.getByRole("button", { name: "Tindakan lain" });
			const menu = admin.getByRole("menu");
			await more.click();
			await expect(
				menu.getByRole("menuitem", { name: "Ajukan" }),
			).toBeVisible();
			expect((await analyzeAxe(admin)).violations).toEqual([]);
			await menu.getByRole("menuitem", { name: "Simpan draf" }).click();
			await expect(admin).toHaveURL(/\/admin\/situs\/berita\/[0-9a-f-]{36}$/);
			await expect(admin.getByText("Draf tersimpan ·")).toBeVisible();

			// The saved post's menu, with Hapus.
			await more.click();
			await expect(menu.getByRole("menuitem", { name: "Hapus" })).toBeVisible();
			expect((await analyzeAxe(admin)).violations).toEqual([]);
			await admin.keyboard.press("Escape");
			await expect(menu).toHaveCount(0);
		} finally {
			await admin.setViewportSize(DESKTOP);
		}
	});
});
