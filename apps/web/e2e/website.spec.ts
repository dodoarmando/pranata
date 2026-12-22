import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { type BrowserContext, expect, type Page, test } from "@playwright/test";
import { analyzeAxe } from "./axe";
import { createContributor } from "./helpers/contributor";
import { SEED } from "./seed/site-seed";
import {
	WEBSITE_ADMIN2_PASSWORD,
	WEBSITE_ADMIN2_USERNAME,
	websiteAdmin2AccessLink,
} from "./stack";

// The website content screens beyond News Posts (R1-C Tasks 10 and on). The
// second website Administrator ("situs2") signs in once, in beforeAll; later
// tasks add their describe blocks here.
const PHOTO = resolve(import.meta.dirname, "fixtures/gps-photo.jpg");
const DESKTOP = { width: 1280, height: 800 };
const ANNOUNCEMENTS = "/admin/situs/pengumuman";
const EVENTS = "/admin/situs/agenda";
const PAGES = "/admin/situs/halaman";
const ALBUMS = "/admin/situs/galeri";
const CONTACTS = "/admin/situs/kontak";
const DOCUMENTS = "/admin/situs/dokumen";
const APBDES = "/admin/situs/apbdes";
const PARTNERS = "/admin/situs/mitra";
const QUICK_LINKS = "/admin/situs/tautan-cepat";
const PDF = resolve(import.meta.dirname, "fixtures/doc.pdf");
const PHONE = { width: 390, height: 844 };
const ID_PATH = /\/[0-9a-f-]{36}$/;

test.describe.configure({ mode: "serial" });

let context: BrowserContext;
let admin: Page;

test.beforeAll(async ({ browser }) => {
	context = await browser.newContext({
		ignoreHTTPSErrors: true,
		viewport: DESKTOP,
	});
	admin = await context.newPage();
	await admin.goto(`/akses${new URL(websiteAdmin2AccessLink()).hash}`);
	await admin.getByLabel("Kata sandi baru").fill(WEBSITE_ADMIN2_PASSWORD);
	await admin.getByLabel("Ulangi kata sandi").fill(WEBSITE_ADMIN2_PASSWORD);
	await admin.getByRole("button", { name: "Simpan kata sandi" }).click();
	await expect(admin).toHaveURL(/\/masuk$/);
	await admin.getByLabel("Nama pengguna").fill(WEBSITE_ADMIN2_USERNAME);
	await admin
		.getByLabel("Kata sandi", { exact: true })
		.fill(WEBSITE_ADMIN2_PASSWORD);
	await admin.getByRole("button", { name: "Masuk", exact: true }).click();
	await expect(admin).toHaveURL(/\/admin$/);
});

test.afterAll(async () => {
	await context.close();
});

async function publishAnnouncement(
	title: string,
	startsOn: string,
	endsOn: string,
) {
	await admin.goto(`${ANNOUNCEMENTS}/baru`);
	await admin.getByLabel("Judul", { exact: true }).fill(title);
	await admin.getByLabel("Berlaku mulai").fill(startsOn);
	await admin.getByLabel("Berlaku sampai").fill(endsOn);
	await admin.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
	await admin.getByRole("button", { name: "Terbitkan" }).click();
	await expect(admin).toHaveURL(ID_PATH);
	await expect(admin.getByText(/^Alamat: \/pengumuman\//)).toBeVisible();
}

async function newEvent(title: string, date: string) {
	await admin.goto(`${EVENTS}/baru`);
	await admin.getByLabel("Judul", { exact: true }).fill(title);
	await admin.getByLabel("Lokasi").fill("Balai Desa");
	await admin.getByLabel("Mulai", { exact: true }).fill(date);
	await admin.getByLabel("Selesai", { exact: true }).fill(date);
	await admin.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
	await admin.locator('input[type="file"]').first().setInputFiles(PHOTO);
	await expect(admin.getByAltText("Foto sampul saat ini")).toBeVisible();
}

test.describe("announcements", () => {
	test("announcement period decides its tab", async () => {
		await publishAnnouncement("Posyandu bulan ini", "2020-01-01", "2099-12-31");
		await publishAnnouncement(
			"Gotong royong akbar",
			"2098-01-01",
			"2099-12-31",
		);

		await admin.goto(ANNOUNCEMENTS);
		await admin.getByRole("tab", { name: "Berlaku", exact: true }).click();
		await expect(
			admin.getByRole("link", { name: "Posyandu bulan ini" }),
		).toBeVisible();
		await expect(
			admin.getByRole("link", { name: "Gotong royong akbar" }),
		).toHaveCount(0);

		await admin.getByRole("tab", { name: "Akan berlaku", exact: true }).click();
		await expect(
			admin.getByRole("link", { name: "Gotong royong akbar" }),
		).toBeVisible();
		await expect(
			admin.getByRole("link", { name: "Posyandu bulan ini" }),
		).toHaveCount(0);
		await expect(
			admin
				.getByRole("row", { name: /Gotong royong akbar/ })
				.getByText("Akan berlaku", { exact: true }),
		).toBeVisible();
	});

	test("the list and the editor have no axe violations", async () => {
		await admin.goto(ANNOUNCEMENTS);
		await expect(
			admin.getByRole("link", { name: "Posyandu bulan ini" }),
		).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		await admin.getByRole("link", { name: "Posyandu bulan ini" }).click();
		await expect(admin.getByLabel("Berlaku mulai")).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);
	});
});

test.describe("events", () => {
	const TITLE = "Senam sehat warga";

	test("event cancelled stays with a badge", async () => {
		await newEvent(TITLE, "2099-01-10");
		await admin.getByRole("button", { name: "Terbitkan" }).click();
		await expect(admin).toHaveURL(ID_PATH);
		await expect(admin.getByText(/^Alamat: \/agenda\//)).toBeVisible();

		await admin.getByRole("button", { name: "Batalkan agenda" }).click();
		const dialog = admin.getByRole("dialog", { name: `Batalkan ${TITLE}?` });
		await dialog.getByLabel("Catatan pembatalan").fill("Hujan deras");
		await dialog.getByRole("button", { name: "Batalkan agenda" }).click();
		await expect(admin.getByText("Dibatalkan", { exact: true })).toBeVisible();
		await expect(admin.getByText("Hujan deras")).toBeVisible();

		await admin.goto(EVENTS);
		await expect(
			admin
				.getByRole("row", { name: new RegExp(TITLE) })
				.getByText("Dibatalkan", { exact: true }),
		).toBeVisible();

		const response = await admin.request.get("/api/public/events");
		expect(response.ok()).toBeTruthy();
		const page = (await response.json()) as {
			items: { title: string; cancelled: boolean }[];
		};
		expect(page.items.find((item) => item.title === TITLE)?.cancelled).toBe(
			true,
		);

		// Taking it back from the list's row menu.
		await admin.getByRole("button", { name: `Menu ${TITLE}` }).click();
		await admin.getByRole("menuitem", { name: "Batalkan pembatalan" }).click();
		await expect(
			admin
				.getByRole("row", { name: new RegExp(TITLE) })
				.getByText("Dibatalkan"),
		).toHaveCount(0);
	});

	test("times are read in the village zone and kept on reload", async () => {
		await admin.goto(EVENTS);
		await admin.getByRole("link", { name: TITLE }).click();
		await admin.reload();
		await expect(admin.getByLabel("Mulai", { exact: true })).toHaveValue(
			"2099-01-10",
		);
		await expect(admin.getByLabel("Mulai (jam)")).toHaveValue("08:00");
		await expect(admin.getByLabel("Selesai (jam)")).toHaveValue("10:00");
		await expect(admin.getByText(/^(WIB|WITA|WIT)$/).first()).toBeVisible();
	});

	test("the list and the editor have no axe violations", async () => {
		await admin.goto(EVENTS);
		await expect(admin.getByRole("link", { name: TITLE })).toBeVisible();
		await expect(
			admin.getByRole("row", { name: new RegExp(TITLE) }),
		).toContainText("Balai Desa");
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		await admin.getByRole("link", { name: TITLE }).click();
		await expect(admin.getByLabel("Lokasi")).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);
	});
});

test.describe("pages", () => {
	// Under "Pemerintahan": the site seed already fills "Profil" and "Informasi".
	const FIRST = "Struktur pemerintahan";
	const SECOND = "Tugas perangkat desa";

	async function publishPage(title: string, menu: string) {
		await admin.goto(`${PAGES}/baru`);
		await admin.getByLabel("Judul", { exact: true }).fill(title);
		await admin.getByRole("combobox", { name: "Menu induk" }).click();
		await admin.getByRole("option", { name: menu, exact: true }).click();
		await admin.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
		await admin.getByRole("button", { name: "Terbitkan" }).click();
		await expect(admin).toHaveURL(ID_PATH);
		await expect(admin.getByText(/^Alamat: \/halaman\//)).toBeVisible();
	}

	test("page is placed and ordered under its menu", async () => {
		await publishPage(FIRST, "Pemerintahan");
		await publishPage(SECOND, "Pemerintahan");

		await admin.goto(PAGES);
		await admin.getByRole("combobox", { name: "Menu induk" }).click();
		await admin
			.getByRole("option", { name: "Pemerintahan", exact: true })
			.click();
		const rows = admin.getByRole("row");
		await expect(rows.nth(1)).toContainText(FIRST);
		await expect(rows.nth(2)).toContainText(SECOND);
		await expect(rows.nth(1)).toContainText(`/halaman/struktur-pemerintahan`);

		await admin.getByRole("button", { name: `Naikkan ${SECOND}` }).click();
		await expect(rows.nth(1)).toContainText(SECOND);
		await expect(rows.nth(2)).toContainText(FIRST);

		const response = await admin.request.get("/api/public/pages");
		expect(response.ok()).toBeTruthy();
		const links = (await response.json()) as {
			title: string;
			parent_menu: string;
		}[];
		expect(
			links
				.filter((link) => link.parent_menu === "government")
				.map((link) => link.title),
		).toEqual([SECOND, FIRST]);
	});

	test("the list and the editor have no axe violations", async () => {
		await admin.goto(PAGES);
		await expect(admin.getByRole("link", { name: FIRST })).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		await admin.getByRole("link", { name: FIRST }).click();
		await expect(admin.getByLabel("Judul", { exact: true })).toHaveValue(FIRST);
		expect((await analyzeAxe(admin)).violations).toEqual([]);
	});
});

test.describe("albums", () => {
	const TITLE = "Tujuh belasan";
	const CAPTION = "Upacara bendera";

	// Different pictures, drawn in the page: the same bytes (or the same
	// picture) would be one asset, and the fixture is already uploaded by now.
	async function photos(
		page: Page,
		pictures = [
			{ name: "satu.jpg", fill: "#2f6f4f", height: 600 },
			{ name: "dua.jpg", fill: "#b5651d", height: 600 },
		],
	) {
		const images = await page.evaluate(async (wanted) => {
			const out: string[] = [];
			for (const { fill, height } of wanted) {
				const canvas = new OffscreenCanvas(800, height);
				const context = canvas.getContext("2d");
				if (!context) throw new Error("no canvas");
				context.fillStyle = fill;
				context.fillRect(0, 0, 800, height);
				context.fillStyle = "#ffffff";
				context.fillRect(100, 100, 300, 200);
				const blob = await canvas.convertToBlob({ type: "image/jpeg" });
				const bytes = new Uint8Array(await blob.arrayBuffer());
				out.push(btoa(String.fromCharCode(...bytes)));
			}
			return out;
		}, pictures);
		return images.map((data, index) => ({
			name: pictures[index]?.name ?? "",
			mimeType: "image/jpeg",
			buffer: Buffer.from(data, "base64"),
		}));
	}

	test("album uploaded from a phone", async () => {
		const phone = await context.newPage();
		await phone.setViewportSize(PHONE);
		try {
			await phone.goto(`${ALBUMS}/baru`);
			await phone.getByLabel("Judul", { exact: true }).fill(TITLE);
			await phone.getByLabel("Tanggal kegiatan").fill("2026-08-17");
			await phone.getByRole("button", { name: "Tindakan lain" }).click();
			await phone.getByRole("menuitem", { name: "Simpan draf" }).click();
			await expect(phone).toHaveURL(ID_PATH);

			// The upload button spans the width of the card on a phone.
			const upload = phone.getByRole("button", { name: "Tambah foto" });
			const width = (await upload.boundingBox())?.width ?? 0;
			expect(width).toBeGreaterThan(280);

			await phone
				.locator('input[type="file"]')
				.setInputFiles(await photos(phone));
			const grid = phone.getByRole("img", { name: /^Foto \d$/ });
			await expect(grid).toHaveCount(2, { timeout: 60_000 });

			// Two columns: the photos sit side by side.
			const first = await grid.nth(0).boundingBox();
			const second = await grid.nth(1).boundingBox();
			expect(Math.abs((first?.y ?? 0) - (second?.y ?? 99))).toBeLessThan(2);
			expect(second?.x ?? 0).toBeGreaterThan((first?.x ?? 0) + 100);

			const saved = phone.waitForResponse(
				(response) =>
					response.request().method() === "PATCH" &&
					response.url().includes("/photos/"),
			);
			const caption = phone.getByLabel("Keterangan foto 1");
			await caption.fill(CAPTION);
			await caption.blur();
			await saved;

			await phone.getByRole("button", { name: "Terbitkan" }).click();
			await expect(phone.getByText(/^Alamat: \/galeri\//)).toBeVisible();

			const response = await phone.request.get(
				"/api/public/albums/tujuh-belasan",
			);
			expect(response.ok()).toBeTruthy();
			const body = (await response.json()) as {
				item: { photos: { caption: string | null }[] };
			};
			expect(body.item.photos).toHaveLength(2);
			expect(body.item.photos[0]?.caption).toBe(CAPTION);
		} finally {
			await phone.close();
		}
	});

	test("sign-in carousel shows the album photo", async ({ browser }) => {
		const response = await admin.request.get(
			"/api/public/albums/tujuh-belasan",
		);
		const album = (await response.json()) as {
			item: { photos: { photo: { variants: { url: string }[] } }[] };
		};
		const urls = album.item.photos[0]?.photo.variants.map((v) => v.url) ?? [];
		expect(urls.length).toBeGreaterThan(0);

		const anonymous = await browser.newContext({
			ignoreHTTPSErrors: true,
			viewport: DESKTOP,
		});
		try {
			const page = await anonymous.newPage();
			await page.goto("/masuk");
			const image = page.locator('section[aria-label="Galeri"] img').first();
			await expect(image).toBeVisible();
			expect(urls).toContain(await image.getAttribute("src"));
		} finally {
			await anonymous.close();
		}
	});

	test("the grid and the editor have no axe violations", async () => {
		await admin.goto(ALBUMS);
		await expect(admin.getByRole("link", { name: TITLE })).toBeVisible();
		await expect(admin.getByText("2 foto", { exact: true })).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		await admin.getByRole("link", { name: TITLE }).click();
		await expect(admin.getByLabel("Judul", { exact: true })).toHaveValue(TITLE);
		await expect(admin.getByLabel("Keterangan foto 1")).toHaveValue(CAPTION);
		expect((await analyzeAxe(admin)).violations).toEqual([]);
	});

	test("album keeps pick order after a failed attach", async () => {
		await admin.goto(`${ALBUMS}/baru`);
		await admin
			.getByLabel("Judul", { exact: true })
			.fill("Urutan foto setelah gagal");
		await admin.getByLabel("Tanggal kegiatan").fill("2026-08-18");
		await admin.getByRole("button", { name: "Simpan draf" }).click();
		await expect(admin).toHaveURL(ID_PATH);
		const id = admin.url().split("/").at(-1);

		// The first attach is refused. It is the first or the second pick (only
		// two upload at once), so it has a later pick to get back in front of.
		let refused = false;
		await admin.route(
			/\/api\/admin\/albums\/[0-9a-f-]{36}\/photos$/,
			(route) => {
				if (refused || route.request().method() !== "POST") {
					return route.fallback();
				}
				refused = true;
				return route.abort("connectionfailed");
			},
		);
		// The heights tell the photos apart once they are in the Album.
		const heights = [600, 500, 400];
		await admin.locator('input[type="file"]').setInputFiles(
			await photos(admin, [
				{ name: "pertama.jpg", fill: "#1d4ed8", height: 600 },
				{ name: "kedua.jpg", fill: "#7e22ce", height: 500 },
				{ name: "ketiga.jpg", fill: "#be123c", height: 400 },
			]),
		);
		const grid = admin.getByRole("img", { name: /^Foto \d$/ });
		const retry = admin.getByRole("button", { name: "Coba lagi" });
		await expect(retry).toBeVisible({ timeout: 60_000 });
		await expect(grid).toHaveCount(2, { timeout: 60_000 });

		await retry.click();
		await expect(grid).toHaveCount(3);
		await expect
			.poll(async () => {
				const response = await admin.request.get(`/api/admin/albums/${id}`);
				const body = (await response.json()) as {
					photos: { asset: { height: number } }[];
				};
				return body.photos.map((photo) => photo.asset.height);
			})
			.toEqual(heights);
		await admin.unrouteAll({ behavior: "wait" });
	});
});

test.describe("important contacts", () => {
	const NAME = "Puskesmas";
	const CATEGORY = "Kesehatan";

	test("contact is grouped under its category", async () => {
		await admin.goto(CONTACTS);
		await admin
			.getByRole("button", { name: "Kelola kategori kontak" })
			.first()
			.click();
		await admin.getByLabel("Nama kategori baru").fill(CATEGORY);
		await admin.getByRole("button", { name: "Tambah kategori" }).click();
		await expect(admin.getByText(CATEGORY, { exact: true })).toBeVisible();
		await admin.keyboard.press("Escape");

		await admin.getByRole("button", { name: "Tambah kontak" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByLabel("Nama", { exact: true }).fill(NAME);
		// The site seed's "Darurat" comes first, so pick the new category.
		await dialog.getByRole("combobox", { name: "Kategori" }).click();
		await admin.getByRole("option", { name: CATEGORY, exact: true }).click();
		await dialog.getByLabel("Telepon").fill("0761 123 456");
		await dialog.getByLabel("Keterangan").fill("Layanan kesehatan desa.");
		await dialog.getByRole("button", { name: "Terbitkan" }).click();
		// The dialog moves to the saved contact: it can be unpublished now.
		await expect(
			dialog.getByRole("button", { name: "Batalkan terbit" }),
		).toBeVisible();
		await expect(dialog.getByLabel("Nama", { exact: true })).toHaveValue(NAME);
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		const response = await admin.request.get("/api/public/contacts");
		expect(response.ok()).toBeTruthy();
		const groups = (await response.json()) as {
			category: { name: string };
			contacts: { name: string; phone: string; tel: string }[];
		}[];
		const group = groups.find((entry) => entry.category.name === CATEGORY);
		expect(group?.contacts).toEqual([
			expect.objectContaining({
				name: NAME,
				phone: "0761 123 456",
				tel: "tel:0761123456",
			}),
		]);

		await admin.keyboard.press("Escape");
		const row = admin.getByRole("row").filter({ hasText: NAME });
		await expect(row).toContainText(CATEGORY);
		await expect(row).toContainText("0761 123 456");
		await expect(row).toContainText("Terbit");
	});

	test("a refused phone is reported in the dialog", async () => {
		await admin.goto(CONTACTS);
		await admin.getByRole("button", { name: "Tambah kontak" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByLabel("Nama", { exact: true }).fill("Nomor salah");
		await dialog.getByLabel("Telepon").fill("abc");
		await dialog.getByRole("button", { name: "Simpan draf" }).click();
		await expect(dialog.getByText("Nomor telepon tidak valid.")).toBeVisible();
	});
});

test.describe("transparency documents", () => {
	const TITLE = "APBDes 2027";

	test("published document downloads as pdf", async () => {
		await admin.goto(DOCUMENTS);
		await admin.getByRole("button", { name: "Unggah dokumen" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByRole("button", { name: "Pilih berkas PDF" }).click();
		// The picker's input is hidden; set the file on it directly.
		// An upload is stored once per content, and the site seed published
		// doc.pdf already; one more byte makes this a file of its own, so
		// unpublishing it really takes the download away.
		await dialog.locator('input[type="file"]').setInputFiles({
			name: "doc.pdf",
			mimeType: "application/pdf",
			buffer: Buffer.concat([readFileSync(PDF), Buffer.from("\n% e2e")]),
		});
		await expect(dialog.getByText("doc.pdf")).toBeVisible();
		await dialog.getByLabel("Judul", { exact: true }).fill(TITLE);
		await dialog.getByLabel("Tahun anggaran").fill("2027");
		await dialog
			.getByLabel("Keterangan")
			.fill("Anggaran pendapatan dan belanja.");
		expect((await analyzeAxe(admin)).violations).toEqual([]);
		await dialog.getByRole("button", { name: "Terbitkan" }).click();
		await expect(
			dialog.getByRole("button", { name: "Batalkan terbit" }),
		).toBeVisible();

		const listed = await admin.request.get("/api/public/documents?year=2027");
		const page = (await listed.json()) as {
			items: { title: string; file: { url: string; name: string } }[];
		};
		const document = page.items.find((entry) => entry.title === TITLE);
		expect(document?.file.name).toBe("apbdes-2027.pdf");
		const url = document?.file.url ?? "";
		const served = await admin.request.get(url);
		expect(served.status()).toBe(200);
		expect(served.headers()["content-type"]).toContain("application/pdf");

		await dialog.getByRole("button", { name: "Batalkan terbit" }).click();
		const confirm = admin.getByRole("alertdialog");
		if (await confirm.isVisible().catch(() => false)) {
			await confirm.getByRole("button", { name: "Batalkan terbit" }).click();
		}
		await expect(
			dialog.getByRole("button", { name: "Terbitkan" }),
		).toBeVisible();
		expect((await admin.request.get(url)).status()).toBe(404);

		await admin.keyboard.press("Escape");
		const row = admin.getByRole("row").filter({ hasText: TITLE });
		await expect(row).toContainText("APBDes");
		await expect(row).toContainText("2027");
		await expect(row).toContainText("Draf");
	});
});

test.describe("apbdes", () => {
	const FIGURES: Record<string, string> = {
		"Pendapatan Asli Desa (PAD)": "120.000.000",
		"Dana Desa": "Rp 1.200.000.000",
		"Alokasi Dana Desa (ADD)": "800000000",
		"Pendapatan lain-lain": "300.000.000,00",
		"Penyelenggaraan Pemerintahan Desa": "792.000.000",
		"Pelaksanaan Pembangunan Desa": "1.000.000.000",
		"Pembinaan Kemasyarakatan": "200.000.000",
		"Pemberdayaan Masyarakat": "385.000.000",
		"Penerimaan pembiayaan": "45.000.000",
	};

	// 2025: the site seed already holds the figures of 2026.
	test("apbdes year with an amendment and realisation", async () => {
		await admin.goto(APBDES);
		await admin.getByRole("button", { name: "Tahun anggaran baru" }).click();
		const ask = admin.getByRole("dialog");
		await ask.getByLabel("Tahun anggaran").fill("2025");
		await ask.getByRole("button", { name: "Lanjut" }).click();
		await admin.getByRole("button", { name: "Isi APBDes awal" }).click();

		await admin.getByLabel("Tanggal penetapan").fill("2025-01-15");
		for (const [label, text] of Object.entries(FIGURES)) {
			const input = admin.getByLabel(label, { exact: true });
			await input.fill(text);
			await input.blur();
		}
		await expect(
			admin.getByLabel("Pendapatan Asli Desa (PAD)", { exact: true }),
		).toHaveValue("120.000.000");
		// The totals follow what is typed.
		const summary = admin
			.locator("dl")
			.filter({ hasText: "Jumlah pendapatan" });
		await expect(summary).toContainText("Rp 2.420.000.000");
		await expect(summary).toContainText("Rp 2.377.000.000");
		await expect(summary).toContainText("Rp 43.000.000");
		await expect(summary).toContainText("Rp 88.000.000");
		await expect(admin.getByText("33,32%")).toBeVisible();

		const pad = admin.getByLabel("Pendapatan Asli Desa (PAD)", { exact: true });
		await pad.fill("1.500,50");
		await pad.blur();
		await expect(
			admin.getByText("Tulis jumlah dalam rupiah penuh, mis. 2.420.000.000."),
		).toBeVisible();
		await pad.fill("120.000.000");
		await pad.blur();

		await admin.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(admin.getByText("Ditetapkan 15 Jan 2025")).toBeVisible();
		await expect(
			admin.getByRole("tab", { name: "APBDes", exact: true }),
		).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		await admin
			.getByRole("button", { name: "Tambah perubahan APBDes" })
			.click();
		await expect(admin.getByLabel("Dana Desa", { exact: true })).toHaveValue(
			"1.200.000.000",
		);
		await admin.getByLabel("Tanggal penetapan").fill("2025-08-20");
		await admin.getByLabel("Dana Desa", { exact: true }).fill("1.300.000.000");
		await admin.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(admin.getByText("Ditetapkan 20 Agu 2025")).toBeVisible();
		await expect(admin.getByRole("tab", { name: "Perubahan" })).toBeVisible();
		await expect(
			admin.getByRole("button", { name: "Hapus versi ini" }),
		).toBeVisible();

		await admin.getByRole("tab", { name: "Realisasi" }).click();
		const income = admin.getByLabel("Pendapatan Asli Desa (PAD)", {
			exact: true,
		});
		await income.fill("150.000.000");
		await income.blur();
		await admin.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(admin.getByText("Melebihi anggaran")).toBeVisible();
		await expect(admin.getByText("125,00%")).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);

		const response = await admin.request.get("/api/public/apbdes?year=2025");
		expect(response.ok()).toBeTruthy();
		const body = (await response.json()) as {
			fiscal_year: number;
			version: { number: number };
			amounts: { income: { dana_desa: number } };
		};
		expect(body.fiscal_year).toBe(2025);
		expect(body.version.number).toBe(2);
		expect(body.amounts.income.dana_desa).toBe(1_300_000_000);
	});
});

test.describe("home page lists", () => {
	async function addPartner(name: string) {
		await admin.getByRole("button", { name: "Tambah mitra" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByLabel("Nama mitra").fill(name);
		await dialog.locator('input[type="file"]').setInputFiles(PHOTO);
		await expect(dialog.getByAltText(`Logo ${name}`)).toBeVisible();
		await dialog
			.getByLabel("Situs web (opsional)")
			.fill("http://bukan-https.id");
		await dialog.getByRole("button", { name: "Simpan" }).click();
		await expect(
			dialog.getByText("Alamat tautan harus diawali https://."),
		).toBeVisible();
		await dialog.getByLabel("Situs web (opsional)").fill("");
		await dialog.getByRole("button", { name: "Simpan" }).click();
		await expect(dialog).toBeHidden();
	}

	// Clicks a Naikkan button and waits for the reorder to be saved: the
	// click returns at once, and a read straight after it can beat the write.
	async function moveUp(name: string) {
		const saved = admin.waitForResponse(
			(response) =>
				response.request().method() !== "GET" &&
				response.url().includes("/api/") &&
				response.ok(),
		);
		await admin.getByRole("button", { name }).click();
		await saved;
	}

	async function addQuickLink(label: string, target: string) {
		await admin.getByRole("button", { name: "Tambah tautan" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByLabel("Teks").fill(label);
		await dialog.getByLabel("Tujuan").fill(target);
		await dialog.getByRole("button", { name: "Simpan" }).click();
		await expect(dialog).toBeHidden();
	}

	test("partner and quick link appear in order", async () => {
		await admin.goto(PARTNERS);
		await addPartner("Bank Rakyat");
		await addPartner("Koperasi Maju");
		// Moving the second added partner up one place puts it above the first;
		// the site seed's partners stay at the top.
		await moveUp("Naikkan Koperasi Maju");
		// The first item cannot move up.
		await expect(
			admin.getByRole("button", {
				name: `Naikkan ${SEED.partners[0]?.name}`,
			}),
		).toBeDisabled();
		const partners = await admin.request.get("/api/public/partners");
		expect(partners.ok()).toBeTruthy();
		expect(
			((await partners.json()) as { name: string }[]).map((p) => p.name),
		).toEqual([
			...SEED.partners.map((partner) => partner.name),
			"Koperasi Maju",
			"Bank Rakyat",
		]);

		await admin.goto(QUICK_LINKS);
		await addQuickLink("Berita", "/berita");
		await addQuickLink("Sejarah", "/halaman/sejarah");
		await admin.getByRole("dialog").waitFor({ state: "hidden" });
		await admin.getByRole("button", { name: "Tambah tautan" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByLabel("Teks").fill("Luar");
		await dialog.getByLabel("Tujuan").fill("https://luar.id");
		await dialog.getByRole("button", { name: "Simpan" }).click();
		await expect(
			dialog.getByText("Tujuan harus alamat di situs ini, diawali /."),
		).toBeVisible();
		await dialog.getByRole("button", { name: "Batal" }).click();
		await moveUp("Naikkan Sejarah");
		await expect(
			admin.getByRole("button", {
				name: `Naikkan ${SEED.quickLinks[0]?.label}`,
			}),
		).toBeDisabled();
		const links = await admin.request.get("/api/public/quick-links");
		expect(links.ok()).toBeTruthy();
		expect(
			((await links.json()) as { label: string; target: string }[]).map((l) => [
				l.label,
				l.target,
			]),
		).toEqual([
			...SEED.quickLinks.map((link) => [link.label, link.target]),
			["Sejarah", "/halaman/sejarah"],
			["Berita", "/berita"],
		]);
	});

	test("both screens have no axe violations with a dialog open", async () => {
		await admin.goto(PARTNERS);
		await expect(admin.getByAltText("Logo Koperasi Maju")).toBeVisible();
		await admin.getByRole("button", { name: "Tambah mitra" }).click();
		await expect(admin.getByRole("dialog")).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);
		await admin.keyboard.press("Escape");
		await admin.goto(QUICK_LINKS);
		await expect(admin.getByRole("cell", { name: "/berita" })).toBeVisible();
		await admin.getByRole("button", { name: "Tambah tautan" }).click();
		await expect(admin.getByRole("dialog")).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);
	});
});

test.describe("home hero and head's welcome", () => {
	const HERO = "/admin/situs/hero";
	const WELCOME = "/admin/situs/sambutan";

	async function csrf(): Promise<Record<string, string>> {
		const me = (await (await admin.request.get("/api/auth/me")).json()) as {
			csrf_token: string;
		};
		return { "x-csrf-token": me.csrf_token };
	}

	test("the hero button needs both parts and the saved hero is public", async () => {
		await admin.goto(HERO);
		await expect(
			admin.getByRole("heading", { name: "Hero beranda", level: 2 }),
		).toBeVisible();
		await admin.getByLabel("Judul", { exact: true }).fill("Selamat datang");
		await admin.getByLabel("Teks tombol").fill("Profil");
		await admin.getByRole("button", { name: "Simpan", exact: true }).click();
		// The same copy also shows as a toast, so look at the field's own error.
		await expect(
			admin.locator('[data-slot="field-error"]').filter({
				hasText: "Isi teks tombol dan tujuannya, atau kosongkan keduanya.",
			}),
		).toBeVisible();

		await admin.getByLabel("Tujuan tombol").fill("/halaman/profil");
		await admin.getByLabel("Subjudul").fill("Desa yang rukun.");
		await admin.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(admin.getByText("Hero beranda disimpan.")).toBeVisible();

		const village = await admin.request.get("/api/public/village");
		expect(village.ok()).toBeTruthy();
		const { home_hero: hero } = (await village.json()) as {
			home_hero: {
				heading: string;
				lead: string;
				button: { label: string; target: string };
			};
		};
		expect(hero.heading).toBe("Selamat datang");
		expect(hero.lead).toBe("Desa yang rukun.");
		expect(hero.button).toEqual({ label: "Profil", target: "/halaman/profil" });
	});

	test("welcome warns when the head's tenure has ended", async () => {
		const headers = await csrf();
		const positions = (await (
			await admin.request.get("/api/admin/positions")
		).json()) as { id: string; kind: string }[];
		const head = positions.find((p) => p.kind === "village_head");
		expect(head, "the village head Position").toBeDefined();
		// The site seed gives the village an active head; end that Tenure for this
		// scenario and reopen it at the end, so the seed is as it was found.
		const active = (await (
			await admin.request.get("/api/admin/tenures?status=active")
		).json()) as { id: string; position: { id: string } }[];
		const seeded = active.find((entry) => entry.position.id === head?.id);
		expect(seeded, "the seeded head's Tenure").toBeDefined();
		const url = `/api/admin/tenures/${seeded?.id}`;
		const ended = await admin.request.post(`${url}/end`, {
			headers,
			data: { ends_on: "2024-12-31" },
		});
		expect(ended.ok(), "end the seeded Tenure").toBeTruthy();
		try {
			const official = await admin.request.post("/api/admin/officials", {
				headers,
				data: { name: "Kepala Uji Sambutan", nipd: null, photo_asset_id: null },
			});
			expect(official.ok(), "create official").toBeTruthy();
			const { id: officialId } = (await official.json()) as { id: string };
			// Far in the past, so it overlaps no other Tenure of the Position.
			const tenure = await admin.request.post("/api/admin/tenures", {
				headers,
				data: {
					position_id: head?.id,
					official_id: officialId,
					kind: "definitive",
					starts_on: "2000-01-01",
					ends_on: "2000-12-31",
					decree_number: null,
				},
			});
			expect(tenure.ok(), "record the tenure").toBeTruthy();

			// Whoever signed last is named: earlier specs may have recorded a head.
			const current = await admin.request.get("/api/admin/welcome");
			const { signer, warning } = (await current.json()) as {
				signer: { name: string; ends_on: string };
				warning: string;
			};
			expect(warning).toBe("head_tenure_ended");

			await admin.goto(WELCOME);
			await expect(
				admin.getByRole("heading", { name: "Sambutan Kepala Desa", level: 2 }),
			).toBeVisible();
			const alert = admin.getByRole("alert").filter({
				hasText: "Sambutan Kepala Desa perlu diperbarui",
			});
			await expect(alert).toBeVisible();
			await expect(alert).toContainText(
				`Teks masih ditandatangani ${signer.name}, yang masa jabatannya berakhir`,
			);
			await expect(
				admin.getByText(`Penanda tangan: ${signer.name} · Kepala Desa`),
			).toBeVisible();
		} finally {
			const reopened = await admin.request.patch(url, {
				headers,
				data: { ends_on: null },
			});
			expect(reopened.ok(), "reopen the seeded Tenure").toBeTruthy();
		}
	});

	test("the welcome is saved and read publicly", async () => {
		await admin.goto(WELCOME);
		await admin
			.getByLabel("Sambutan", { exact: true })
			.fill("Salam sejahtera.\n\nTerima kasih.");
		await admin.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(admin.getByText("Sambutan disimpan.")).toBeVisible();
		const welcome = await admin.request.get("/api/public/welcome");
		expect(welcome.ok()).toBeTruthy();
		const body = (await welcome.json()) as { paragraphs: string[] };
		expect(body.paragraphs).toEqual(["Salam sejahtera.", "Terima kasih."]);
	});

	test("both screens have no axe violations", async () => {
		for (const path of [HERO, WELCOME]) {
			await admin.goto(path);
			await expect(admin.getByRole("heading", { level: 2 })).toBeVisible();
			expect((await analyzeAxe(admin)).violations, path).toEqual([]);
		}
	});
});

test.describe("dashboard", () => {
	test("dashboard shows pending content", async ({ browser }) => {
		const pending = async () =>
			(
				(await (await admin.request.get("/api/admin/dashboard")).json()) as {
					pending_content: { total: number };
				}
			).pending_content.total;
		const before = await pending();

		const account = await createContributor(admin.request, {
			username: "penulis-dasbor",
			permissions: ["content.write"],
			adminPassword: WEBSITE_ADMIN2_PASSWORD,
		});
		const writerContext = await browser.newContext({
			ignoreHTTPSErrors: true,
			viewport: DESKTOP,
		});
		try {
			const writer = await writerContext.newPage();
			const login = await writer.request.post("/api/auth/login", {
				data: { username: account.username, password: account.password },
			});
			expect(login.ok()).toBeTruthy();
			await writer.goto("/admin/situs/berita/baru");
			await writer
				.getByLabel("Judul", { exact: true })
				.fill("Berita dari dasbor");
			await writer.getByRole("textbox", { name: "Isi" }).fill("Isi berita.");
			await writer.locator('input[type="file"]').first().setInputFiles(PHOTO);
			await expect(writer.getByAltText("Foto sampul saat ini")).toBeVisible();
			await writer.getByLabel("Keterangan foto").fill("Sawah");
			await writer.getByRole("button", { name: "Ajukan" }).click();
			await expect(writer).toHaveURL(ID_PATH);

			// The contributor's own card counts it.
			await writer.goto("/admin");
			await expect(writer.getByText("Konten saya")).toBeVisible();
			await expect(writer.getByText("0 draf · 1 diajukan")).toBeVisible();
			await expect(writer.getByText("Konten menunggu terbit")).toHaveCount(0);
		} finally {
			await writerContext.close();
		}

		await admin.goto("/admin");
		await expect(admin.getByText("Konten menunggu terbit")).toBeVisible();
		expect(await pending()).toBe(before + 1);
		await admin.getByRole("link", { name: /^\d+ berita$/ }).click();
		await expect(admin).toHaveURL(/\/admin\/situs\/berita\?tab=submitted$/);
		await expect(
			admin.getByRole("tab", { name: /^Diajukan/, selected: true }),
		).toBeVisible();
		await expect(admin.getByText("Berita dari dasbor")).toBeVisible();
	});

	test("the dashboard has no axe violations", async () => {
		await admin.goto("/admin");
		await expect(
			admin.getByRole("heading", { name: /^Selamat datang, / }),
		).toBeVisible();
		await expect(admin.getByText("Perubahan terbaru")).toBeVisible();
		expect((await analyzeAxe(admin)).violations).toEqual([]);
	});
});

test.describe("editor accessibility", () => {
	test("the new-item screens have no axe violations", async () => {
		for (const kind of [
			"berita",
			"pengumuman",
			"agenda",
			"halaman",
			"galeri",
		]) {
			const path = `/admin/situs/${kind}/baru`;
			await admin.goto(path);
			await expect(admin.getByLabel("Judul", { exact: true })).toBeVisible();
			await expect(
				admin.getByRole("button", { name: "Terbitkan" }),
			).toBeVisible();
			// The rich text editor loads after the form.
			if (kind !== "galeri") {
				await expect(admin.getByRole("textbox", { name: "Isi" })).toBeVisible();
			}
			expect((await analyzeAxe(admin)).violations, path).toEqual([]);
		}
	});

	test("the read-only editor has no axe violations", async ({ browser }) => {
		const title = "Berita hanya untuk dibaca";
		await admin.goto("/admin/situs/berita/baru");
		await admin.getByLabel("Judul", { exact: true }).fill(title);
		await admin.getByRole("textbox", { name: "Isi" }).fill("Isi berita.");
		await admin.getByRole("button", { name: "Terbitkan" }).click();
		await expect(admin).toHaveURL(ID_PATH);
		const address = admin.url();

		const account = await createContributor(admin.request, {
			username: "pembaca-berita",
			permissions: ["content.write"],
			adminPassword: WEBSITE_ADMIN2_PASSWORD,
		});
		const readerContext = await browser.newContext({
			ignoreHTTPSErrors: true,
			viewport: DESKTOP,
		});
		try {
			const reader = await readerContext.newPage();
			const login = await reader.request.post("/api/auth/login", {
				data: { username: account.username, password: account.password },
			});
			expect(login.ok()).toBeTruthy();
			await reader.goto(address);
			await expect(reader.getByLabel("Judul", { exact: true })).toHaveValue(
				title,
			);
			await expect(reader.getByText("Isi berita.")).toBeVisible();
			await expect(
				reader.getByRole("button", { name: "Terbitkan" }),
			).toHaveCount(0);
			await expect(reader.getByRole("button", { name: "Simpan" })).toHaveCount(
				0,
			);
			expect((await analyzeAxe(reader)).violations).toEqual([]);
		} finally {
			await readerContext.close();
		}
	});
});
