import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import {
	getAddAlbumPhotosUrl,
	getCreateAlbumUrl,
	getGetAlbumUrl,
	getUpdateAlbumPhotoUrl,
} from "../src/api/generated/albums/albums";
import { getCreateAnnouncementUrl } from "../src/api/generated/announcements/announcements";
import {
	getDeleteApbdesVersionUrl,
	getListApbdesYearsUrl,
} from "../src/api/generated/apbdes/apbdes";
import {
	getDeleteContactCategoryUrl,
	getListContactCategoriesUrl,
} from "../src/api/generated/categories/categories";
import {
	getDeleteContentUrl,
	getListContentUrl,
} from "../src/api/generated/content/content";
import { getGetDashboardUrl } from "../src/api/generated/dashboard/dashboard";
import { getCreateEventUrl } from "../src/api/generated/events/events";
import {
	getEndTenureUrl,
	getListPositionsUrl,
	getListTenuresUrl,
	getUpdateTenureUrl,
} from "../src/api/generated/government/government";
import type {
	Album,
	ApbdesYearSummary,
	ContactCategory,
	ContentList,
	Dashboard,
	HeadsWelcome,
	Partner,
	PositionDetail,
	PublicEventPage,
	QuickLink,
	TenureDetail,
} from "../src/api/generated/model";
import {
	getCreatePageUrl,
	getReorderPagesUrl,
} from "../src/api/generated/pages/pages";
import {
	getCreatePartnerUrl,
	getDeletePartnerUrl,
	getListPartnersUrl,
	getReorderPartnersUrl,
} from "../src/api/generated/partners/partners";
import {
	getCreateQuickLinkUrl,
	getDeleteQuickLinkUrl,
	getListQuickLinksUrl,
	getReorderQuickLinksUrl,
} from "../src/api/generated/quick-links/quick-links";
import {
	getGetHeadsWelcomeUrl,
	getPutHeadsWelcomeUrl,
} from "../src/api/generated/website/website";
import { getListPublicEventsUrl } from "../src/api/public/client";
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
	setHero,
	submit,
	tag,
} from "./helpers/arrange";
import { doc, SEED } from "./seed/site-seed";

// The website content screens beyond News Posts (R1-C Tasks 10 and on).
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
const { password: ADMIN_PASSWORD } = ADMINISTRATORS.website;

// Every test starts signed in as the website Administrator (auth.setup.ts) and
// sets up what it reads, so none depends on another.
test.use({ viewport: DESKTOP, storageState: sessionFile("website") });

async function publishAnnouncement(
	page: Page,
	title: string,
	startsOn: string,
	endsOn: string,
) {
	await page.goto(`${ANNOUNCEMENTS}/baru`);
	await page.getByLabel("Judul", { exact: true }).fill(title);
	await page.getByLabel("Berlaku mulai").fill(startsOn);
	await page.getByLabel("Berlaku sampai").fill(endsOn);
	await page.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
	await page.getByRole("button", { name: "Terbitkan" }).click();
	await expect(page).toHaveURL(ID_PATH);
	await expect(page.getByText(/^Alamat: \/pengumuman\//)).toBeVisible();
}

// Fills the new Event form, without saving it.
async function newEvent(page: Page, title: string, date: string) {
	await page.goto(`${EVENTS}/baru`);
	await page.getByLabel("Judul", { exact: true }).fill(title);
	await page.getByLabel("Lokasi").fill("Balai Desa");
	await page.getByLabel("Mulai", { exact: true }).fill(date);
	await page.getByLabel("Selesai", { exact: true }).fill(date);
	await page.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
	await page.locator('input[type="file"]').first().setInputFiles(PHOTO);
	await expect(page.getByAltText("Foto sampul saat ini")).toBeVisible();
}

// The public list gives nine Events a page: reads until it finds `title`.
async function publicEvent(page: Page, title: string) {
	for (let number = 1; ; number++) {
		const response = await page.request.get(
			getListPublicEventsUrl({ page: String(number) }),
		);
		expect(response.ok()).toBeTruthy();
		const { items } = (await response.json()) as PublicEventPage;
		const found = items.find((item) => item.title === title);
		if (found || items.length === 0) return found;
	}
}

function aPhoto(api: Api) {
	return anAsset(api, "image", {
		name: "gps-photo.jpg",
		mimeType: "image/jpeg",
		buffer: readFileSync(PHOTO),
	});
}

// Clicks a Naikkan button and waits for its reorder to be saved: the click
// returns at once, and a read straight after it can beat the write.
async function moveUp(page: Page, name: string, path: string) {
	const saved = page.waitForResponse(
		(response) =>
			response.request().method() === "PUT" &&
			new URL(response.url()).pathname === path,
	);
	await page.getByRole("button", { name, exact: true }).click();
	expect((await saved).ok(), `PUT ${path}`).toBeTruthy();
}

test.describe("announcements", () => {
	test("announcement period decides its tab", async ({ page }) => {
		const suffix = tag();
		const current = `Posyandu bulan ini ${suffix}`;
		const later = `Gotong royong akbar ${suffix}`;
		await publishAnnouncement(page, current, "2020-01-01", "2099-12-31");
		await publishAnnouncement(page, later, "2098-01-01", "2099-12-31");

		await page.goto(ANNOUNCEMENTS);
		await page.getByRole("tab", { name: "Berlaku", exact: true }).click();
		await expect(page.getByRole("link", { name: current })).toBeVisible();
		await expect(page.getByRole("link", { name: later })).toHaveCount(0);

		await page.getByRole("tab", { name: "Akan berlaku", exact: true }).click();
		await expect(page.getByRole("link", { name: later })).toBeVisible();
		await expect(page.getByRole("link", { name: current })).toHaveCount(0);
		await expect(
			page
				.getByRole("row", { name: new RegExp(later) })
				.getByText("Akan berlaku", { exact: true }),
		).toBeVisible();
	});

	test("the list and the editor have no axe violations", async ({ page }) => {
		const api = await arrange(page.request);
		const suffix = tag();
		const title = `Posyandu bulan ini ${suffix}`;
		// One in effect and one still to come, so the list shows both badges.
		for (const [name, startsOn] of [
			[title, "2020-01-01"],
			[`Gotong royong akbar ${suffix}`, "2098-01-01"],
		]) {
			const draft = await api.post<{ id: string; updated_at: string }>(
				getCreateAnnouncementUrl(),
				{
					title: name,
					body: doc(`Isi ${name}.`),
					starts_on: startsOn,
					ends_on: "2099-12-31",
				},
			);
			await publish(api, draft);
		}

		await page.goto(ANNOUNCEMENTS);
		await expect(page.getByRole("link", { name: title })).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);

		await page.getByRole("link", { name: title }).click();
		await expect(page.getByLabel("Berlaku mulai")).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);
	});
});

test.describe("events", () => {
	test("event cancelled stays with a badge", async ({ page }) => {
		const title = `Senam sehat warga ${tag()}`;
		await newEvent(page, title, "2099-01-10");
		await page.getByRole("button", { name: "Terbitkan" }).click();
		await expect(page).toHaveURL(ID_PATH);
		await expect(page.getByText(/^Alamat: \/agenda\//)).toBeVisible();

		await page.getByRole("button", { name: "Tandai dibatalkan" }).click();
		const dialog = page.getByRole("dialog", {
			name: `Tandai ${title} dibatalkan?`,
		});
		await dialog.getByLabel("Catatan pembatalan").fill("Hujan deras");
		await dialog.getByRole("button", { name: "Tandai dibatalkan" }).click();
		await expect(page.getByText("Dibatalkan", { exact: true })).toBeVisible();
		await expect(page.getByText("Hujan deras")).toBeVisible();

		await page.goto(EVENTS);
		const row = page.getByRole("row", { name: new RegExp(title) });
		await expect(row.getByText("Dibatalkan", { exact: true })).toBeVisible();
		expect((await publicEvent(page, title))?.cancelled).toBe(true);

		// Taking it back from the list's row menu.
		await page.getByRole("button", { name: `Menu ${title}` }).click();
		await page.getByRole("menuitem", { name: "Jadikan aktif lagi" }).click();
		await expect(row).toBeVisible();
		await expect(row.getByText("Dibatalkan")).toHaveCount(0);
	});

	test("times are read in the village zone and kept on reload", async ({
		page,
	}) => {
		const title = `Senam sehat warga ${tag()}`;
		// Saved from the form, whose default times are read back below.
		await newEvent(page, title, "2099-01-10");
		await page.getByRole("button", { name: "Terbitkan" }).click();
		await expect(page).toHaveURL(ID_PATH);

		await page.goto(EVENTS);
		await page.getByRole("link", { name: title }).click();
		await page.reload();
		await expect(page.getByLabel("Mulai", { exact: true })).toHaveValue(
			"2099-01-10",
		);
		await expect(page.getByLabel("Mulai (jam)")).toHaveValue("08:00");
		await expect(page.getByLabel("Selesai (jam)")).toHaveValue("10:00");
		await expect(page.getByText(/^(WIB|WITA|WIT)$/).first()).toBeVisible();
	});

	test("the list and the editor have no axe violations", async ({ page }) => {
		const api = await arrange(page.request);
		const title = `Senam sehat warga ${tag()}`;
		const draft = await api.post<{ id: string; updated_at: string }>(
			getCreateEventUrl(),
			{
				title,
				body: doc(`Isi ${title}.`),
				location: "Balai Desa",
				starts_at: "2099-01-10T08:00:00+07:00",
				ends_at: "2099-01-10T10:00:00+07:00",
				cover_asset_id: (await aPhoto(api)).id,
			},
		);
		await publish(api, draft);

		await page.goto(EVENTS);
		await expect(page.getByRole("link", { name: title })).toBeVisible();
		await expect(
			page.getByRole("row", { name: new RegExp(title) }),
		).toContainText("Balai Desa");
		expect((await analyzeAxe(page)).violations).toEqual([]);

		await page.getByRole("link", { name: title }).click();
		await expect(page.getByLabel("Lokasi")).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);
	});
});

test.describe("pages", () => {
	// Under "Pemerintahan": the site seed already fills "Profil" and "Informasi".
	// The list offers its Naikkan buttons only while the menu fits on one page of
	// 20, so a test removes what it put there.
	// The title suffix of what the running test puts there; removed after it,
	// also when it failed.
	let added = "";
	test.afterEach(async ({ page }) => {
		if (!added) return;
		const api = await arrange(page.request);
		const { items } = await api.get<ContentList>(
			getListContentUrl({ kind: "page", q: added }),
		);
		added = "";
		// Deleting a published Page needs Sudo Mode.
		await api.sudo(ADMIN_PASSWORD);
		for (const item of items) await api.delete(getDeleteContentUrl(item.id));
	});

	async function publishPage(page: Page, title: string, menu: string) {
		await page.goto(`${PAGES}/baru`);
		await page.getByLabel("Judul", { exact: true }).fill(title);
		await page.getByRole("combobox", { name: "Menu induk" }).click();
		await page.getByRole("option", { name: menu, exact: true }).click();
		await page.getByRole("textbox", { name: "Isi" }).fill(`Isi ${title}.`);
		await page.getByRole("button", { name: "Terbitkan" }).click();
		await expect(page).toHaveURL(ID_PATH);
		await expect(page.getByText(/^Alamat: \/halaman\//)).toBeVisible();
	}

	test("page is placed and ordered under its menu", async ({ page }) => {
		const suffix = tag();
		added = suffix;
		const first = `Struktur pemerintahan ${suffix}`;
		const second = `Tugas perangkat desa ${suffix}`;
		await publishPage(page, first, "Pemerintahan");
		await publishPage(page, second, "Pemerintahan");

		await page.goto(PAGES);
		await page.getByRole("combobox", { name: "Menu induk" }).click();
		await page
			.getByRole("option", { name: "Pemerintahan", exact: true })
			.click();
		const rows = page.getByRole("row").filter({ hasText: suffix });
		await expect(rows).toHaveCount(2);
		await expect(rows.nth(0)).toContainText(first);
		await expect(rows.nth(1)).toContainText(second);
		await expect(rows.nth(0)).toContainText(
			`/halaman/struktur-pemerintahan-${suffix}`,
		);

		await moveUp(page, `Naikkan ${second}`, getReorderPagesUrl());
		await expect(rows.nth(0)).toContainText(second);
		await expect(rows.nth(1)).toContainText(first);

		const response = await page.request.get("/api/public/pages");
		expect(response.ok()).toBeTruthy();
		const links = (await response.json()) as {
			title: string;
			parent_menu: string;
		}[];
		expect(
			links
				.filter((link) => link.parent_menu === "government")
				.map((link) => link.title)
				.filter((title) => title.endsWith(suffix)),
		).toEqual([second, first]);
	});

	test("the list and the editor have no axe violations", async ({ page }) => {
		const api = await arrange(page.request);
		added = tag();
		const title = `Struktur pemerintahan ${added}`;
		const draft = await api.post<{ id: string; updated_at: string }>(
			getCreatePageUrl(),
			{ title, body: doc(`Isi ${title}.`), parent_menu: "government" },
		);
		await publish(api, draft);

		await page.goto(PAGES);
		await expect(page.getByRole("link", { name: title })).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);

		await page.getByRole("link", { name: title }).click();
		await expect(page.getByLabel("Judul", { exact: true })).toHaveValue(title);
		expect((await analyzeAxe(page)).violations).toEqual([]);
	});
});

test.describe("albums", () => {
	const CAPTION = "Upacara bendera";

	// Different pictures, drawn in the page: the same bytes (or the same
	// picture) would be one asset, and the fixture is uploaded by other tests.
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

	// Pictures no other Album has, so what shows them is this one.
	function ownPictures() {
		const fill = () =>
			`#${Math.floor(Math.random() * 0x1000000)
				.toString(16)
				.padStart(6, "0")}`;
		return [
			{ name: "satu.jpg", fill: fill(), height: 600 },
			{ name: "dua.jpg", fill: fill(), height: 600 },
		];
	}

	// A published Album of the test's own two photos, the first one captioned.
	async function anAlbum(page: Page, title: string) {
		const api = await arrange(page.request);
		const draft = await api.post<Album>(getCreateAlbumUrl(), {
			title,
			held_on: "2026-08-17",
		});
		const assets: string[] = [];
		for (const file of await photos(page, ownPictures())) {
			assets.push((await anAsset(api, "image", file)).id);
		}
		await api.post(getAddAlbumPhotosUrl(draft.id), { asset_ids: assets });
		await api.patch(getUpdateAlbumPhotoUrl(draft.id, assets[0] ?? ""), {
			caption: CAPTION,
		});
		const captioned = await api.get<Album>(getGetAlbumUrl(draft.id));
		return publish<Album>(api, captioned);
	}

	test("album uploaded from a phone", async ({ page: phone }) => {
		const title = `Tujuh belasan ${tag()}`;
		await phone.setViewportSize(PHONE);
		await phone.goto(`${ALBUMS}/baru`);
		await phone.getByLabel("Judul", { exact: true }).fill(title);
		await phone.getByLabel("Tanggal kegiatan").fill("2026-08-17");
		await phone.getByRole("button", { name: "Lanjut tambah foto" }).click();
		await expect(phone).toHaveURL(ID_PATH);

		// The upload button spans the width of the card on a phone.
		const upload = phone.getByRole("button", {
			name: "Tambah foto",
			exact: true,
		});
		await expect(upload).toBeVisible();
		const width = (await upload.boundingBox())?.width ?? 0;
		expect(width).toBeGreaterThan(280);

		await phone
			.locator('input[type="file"]')
			.setInputFiles(await photos(phone));
		const grid = phone.getByRole("img", { name: /^Foto \d$/ });
		await expect(grid).toHaveCount(2, { timeout: 60_000 });

		// The photo sits beside its caption, which has the wider part of the row.
		const caption = phone.getByLabel("Keterangan foto 1");
		const photo = await grid.nth(0).boundingBox();
		const field = await caption.boundingBox();
		expect(field?.x ?? 0).toBeGreaterThan((photo?.x ?? 0) + 100);
		expect(field?.y ?? 0).toBeLessThan((photo?.y ?? 0) + 10);
		expect(field?.width ?? 0).toBeGreaterThan(photo?.width ?? 999);

		const saved = phone.waitForResponse(
			(response) =>
				response.request().method() === "PATCH" &&
				response.url().includes("/photos/"),
		);
		await caption.fill(CAPTION);
		await caption.blur();
		await saved;

		await phone.getByRole("button", { name: "Terbitkan" }).click();
		const address = phone.getByText(/^Alamat: \/galeri\//);
		await expect(address).toBeVisible();
		const slug = ((await address.textContent()) ?? "").replace(
			"Alamat: /galeri/",
			"",
		);

		const response = await phone.request.get(`/api/public/albums/${slug}`);
		expect(response.ok()).toBeTruthy();
		const body = (await response.json()) as {
			item: { photos: { caption: string | null }[] };
		};
		expect(body.item.photos).toHaveLength(2);
		expect(body.item.photos[0]?.caption).toBe(CAPTION);
	});

	test("sign-in carousel shows the album photo", async ({ page, browser }) => {
		// The latest published Album is the carousel's first slide.
		const { slug } = await anAlbum(page, `Tujuh belasan ${tag()}`);
		const response = await page.request.get(`/api/public/albums/${slug}`);
		const album = (await response.json()) as {
			item: { photos: { photo: { variants: { url: string }[] } }[] };
		};
		const urls = album.item.photos[0]?.photo.variants.map((v) => v.url) ?? [];
		expect(urls.length).toBeGreaterThan(0);

		const anonymous = await browser.newContext({
			storageState: ANONYMOUS,
			viewport: DESKTOP,
		});
		const visitor = await anonymous.newPage();
		await visitor.goto("/masuk");
		const image = visitor.locator('section[aria-label="Galeri"] img').first();
		await expect(image).toBeVisible();
		expect(urls).toContain(await image.getAttribute("src"));
		await anonymous.close();
	});

	test("the grid and the editor have no axe violations", async ({ page }) => {
		const title = `Tujuh belasan ${tag()}`;
		await anAlbum(page, title);
		await page.goto(ALBUMS);
		await expect(page.getByRole("link", { name: title })).toBeVisible();
		await expect(
			page
				.getByRole("listitem")
				.filter({ hasText: title })
				.getByText("2 foto", { exact: true }),
		).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);

		await page.getByRole("link", { name: title }).click();
		await expect(page.getByLabel("Judul", { exact: true })).toHaveValue(title);
		await expect(page.getByLabel("Keterangan foto 1")).toHaveValue(CAPTION);
		expect((await analyzeAxe(page)).violations).toEqual([]);
	});

	test("album keeps pick order after a failed attach", async ({
		page: admin,
	}) => {
		await admin.goto(`${ALBUMS}/baru`);
		await admin
			.getByLabel("Judul", { exact: true })
			.fill(`Urutan foto setelah gagal ${tag()}`);
		await admin.getByLabel("Tanggal kegiatan").fill("2026-08-18");
		await admin.getByRole("button", { name: "Lanjut tambah foto" }).click();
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
	// The suffix of what the running test adds; removed after it, also when it
	// failed. There may be only 30 Contact Categories.
	let added = "";
	test.afterEach(async ({ page }) => {
		if (!added) return;
		const api = await arrange(page.request);
		const { items } = await api.get<ContentList>(
			getListContentUrl({ kind: "important_contact", q: added }),
		);
		await api.sudo(ADMIN_PASSWORD);
		for (const item of items) await api.delete(getDeleteContentUrl(item.id));
		const categories = await api.get<ContactCategory[]>(
			getListContactCategoriesUrl(),
		);
		for (const category of categories.filter((c) => c.name.endsWith(added))) {
			await api.delete(getDeleteContactCategoryUrl(category.id));
		}
		added = "";
	});

	test("contact is grouped under its category", async ({ page: admin }) => {
		const suffix = tag();
		added = suffix;
		const NAME = `Puskesmas ${suffix}`;
		const CATEGORY = `Kesehatan ${suffix}`;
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
		// Published: nothing is left to do here, so the dialog closes.
		await expect(dialog).toHaveCount(0);
		await admin.getByRole("button", { name: NAME, exact: true }).click();
		await expect(
			dialog.getByRole("button", { name: "Tarik dari situs" }),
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

	test("a refused phone is reported in the dialog", async ({ page: admin }) => {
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
	test("published document downloads as pdf", async ({ page: admin }) => {
		const suffix = tag();
		const TITLE = `APBDes 2027 ${suffix}`;
		await admin.goto(DOCUMENTS);
		await admin.getByRole("button", { name: "Unggah dokumen" }).click();
		const dialog = admin.getByRole("dialog");
		await dialog.getByRole("button", { name: "Pilih berkas PDF" }).click();
		// The picker's input is hidden; set the file on it directly.
		// An upload is stored once per content, and the site seed published
		// doc.pdf already; the added bytes make this a file of its own, so
		// unpublishing it really takes the download away.
		await dialog.locator('input[type="file"]').setInputFiles({
			name: "doc.pdf",
			mimeType: "application/pdf",
			buffer: Buffer.concat([
				readFileSync(PDF),
				Buffer.from(`\n% e2e ${suffix}`),
			]),
		});
		await expect(dialog.getByText("doc.pdf")).toBeVisible();
		await dialog.getByLabel("Judul", { exact: true }).fill(TITLE);
		await dialog.getByLabel("Tahun anggaran").fill("2027");
		await dialog
			.getByLabel("Keterangan")
			.fill("Anggaran pendapatan dan belanja.");
		expect((await analyzeAxe(admin)).violations).toEqual([]);
		await dialog.getByRole("button", { name: "Terbitkan" }).click();
		await expect(dialog).toHaveCount(0);

		const listed = await admin.request.get("/api/public/documents?year=2027");
		const page = (await listed.json()) as {
			items: { title: string; file: { url: string; name: string } }[];
		};
		const document = page.items.find((entry) => entry.title === TITLE);
		expect(document?.file.name).toBe(`apbdes-2027-${suffix}.pdf`);
		const url = document?.file.url ?? "";
		const served = await admin.request.get(url);
		expect(served.status()).toBe(200);
		expect(served.headers()["content-type"]).toContain("application/pdf");

		await admin.getByRole("button", { name: TITLE, exact: true }).click();
		await dialog.getByRole("button", { name: "Tarik dari situs" }).click();
		const confirm = admin.getByRole("alertdialog");
		if (await confirm.isVisible().catch(() => false)) {
			await confirm.getByRole("button", { name: "Tarik dari situs" }).click();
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
	const YEAR = 2025;

	// A year is recorded once: the test clears it first, and afterwards so the
	// public site keeps the seed's one.
	async function removeYear(api: Api) {
		const years = await api.get<ApbdesYearSummary[]>(getListApbdesYearsUrl());
		const versions =
			years.find((entry) => entry.fiscal_year === YEAR)?.versions ?? [];
		if (versions.length === 0) return;
		await api.sudo(ADMIN_PASSWORD);
		// Only the latest can be deleted; the first takes the realisations along.
		for (const version of [...versions].sort((a, b) => b.number - a.number)) {
			await api.delete(getDeleteApbdesVersionUrl(version.id));
		}
	}

	test.afterEach(async ({ page }) => {
		await removeYear(await arrange(page.request));
	});

	test("a figure typed over the 0 is not joined to it", async ({ page }) => {
		await page.goto("/admin/situs/apbdes");
		await page.getByRole("button", { name: "Tahun anggaran baru" }).click();
		await page
			.getByLabel("Tahun anggaran", { exact: true })
			.last()
			.fill("2031");
		await page.getByRole("button", { name: "Lanjut" }).click();
		await page.getByRole("button", { name: "Isi APBDes awal" }).click();
		const field = page.getByLabel("Dana Desa", { exact: true });
		await expect(field).toHaveValue("0");
		// Where a mouse lands: before the 0, in the middle, and after it.
		const width = (await field.boundingBox())?.width ?? 0;
		for (const x of [6, width / 2, width - 6]) {
			await field.click({ position: { x, y: 10 } });
			await page.keyboard.type("45000000");
			await page.keyboard.press("Tab");
			await expect(field).toHaveValue("45.000.000");
			await field.fill("0");
			await page.keyboard.press("Tab");
			await expect(field).toHaveValue("0");
		}

		// Spending without income to match is said before it is saved.
		await page
			.getByLabel("Pembinaan Kemasyarakatan", { exact: true })
			.fill("20000000");
		await expect(page.getByText("Anggaran belum seimbang")).toBeVisible();

		// Nor is what was typed lost without a word.
		await page.getByRole("link", { name: "Kontak penting" }).click();
		const ask = page.getByRole("dialog", { name: "Perubahan belum disimpan" });
		await ask.getByRole("button", { name: "Tetap di sini" }).click();
		await expect(
			page.getByLabel("Pembinaan Kemasyarakatan", { exact: true }),
		).toHaveValue("20.000.000");
		await page.getByRole("link", { name: "Kontak penting" }).click();
		await ask.getByRole("button", { name: "Tinggalkan" }).click();
		await expect(page).toHaveURL(/\/admin\/situs\/kontak$/);
	});

	test("apbdes year with an amendment and realisation", async ({
		page: admin,
	}) => {
		await removeYear(await arrange(admin.request));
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
		// The panel left behind stays in the page, inert, for a frame or so.
		const income = admin
			.getByRole("tabpanel", { name: "Realisasi" })
			.getByLabel("Pendapatan Asli Desa (PAD)", { exact: true });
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
	const seededPartners = SEED.partners.map((partner) => partner.name);
	const seededLinks = SEED.quickLinks.map((link) => link.label);

	// Only these tests write the home page's lists, and there may be only six
	// Quick Links: whatever is not the seed's goes before and after.
	async function removeAdded(api: Api) {
		for (const partner of await api.get<Partner[]>(getListPartnersUrl())) {
			if (!seededPartners.includes(partner.name))
				await api.delete(getDeletePartnerUrl(partner.id));
		}
		for (const link of await api.get<QuickLink[]>(getListQuickLinksUrl())) {
			if (!seededLinks.includes(link.label))
				await api.delete(getDeleteQuickLinkUrl(link.id));
		}
	}

	test.beforeEach(async ({ page }) => {
		await removeAdded(await arrange(page.request));
	});
	test.afterEach(async ({ page }) => {
		await removeAdded(await arrange(page.request));
	});

	async function addPartner(page: Page, name: string) {
		await page.getByRole("button", { name: "Tambah mitra" }).click();
		const dialog = page.getByRole("dialog");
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

	async function addQuickLink(page: Page, label: string, target: string) {
		await page.getByRole("button", { name: "Tambah tautan" }).click();
		const dialog = page.getByRole("dialog");
		await dialog.getByLabel("Teks").fill(label);
		await dialog.getByLabel("Tujuan").fill(target);
		await dialog.getByRole("button", { name: "Simpan" }).click();
		await expect(dialog).toBeHidden();
	}

	test("partner and quick link appear in order", async ({ page }) => {
		const suffix = tag();
		const bank = `Bank Rakyat ${suffix}`;
		const coop = `Koperasi Maju ${suffix}`;
		const news = `Berita ${suffix}`;
		const history = `Sejarah ${suffix}`;

		await page.goto(PARTNERS);
		await addPartner(page, bank);
		await addPartner(page, coop);
		// Moving the second added partner up one place puts it above the first;
		// the site seed's partners stay at the top.
		await moveUp(page, `Naikkan ${coop}`, getReorderPartnersUrl());
		// The first item cannot move up.
		await expect(
			page.getByRole("button", { name: `Naikkan ${seededPartners[0]}` }),
		).toBeDisabled();
		const partners = await page.request.get("/api/public/partners");
		expect(partners.ok()).toBeTruthy();
		expect(
			((await partners.json()) as { name: string }[]).map((p) => p.name),
		).toEqual([...seededPartners, coop, bank]);

		await page.goto(QUICK_LINKS);
		await addQuickLink(page, news, "/berita");
		await addQuickLink(page, history, "/halaman/sejarah");
		await page.getByRole("dialog").waitFor({ state: "hidden" });
		await page.getByRole("button", { name: "Tambah tautan" }).click();
		const dialog = page.getByRole("dialog");
		await dialog.getByLabel("Teks").fill("Luar");
		await dialog.getByLabel("Tujuan").fill("https://luar.id");
		await dialog.getByRole("button", { name: "Simpan" }).click();
		await expect(dialog.getByText(/^Pilih halaman dari daftar/)).toBeVisible();
		await dialog.getByRole("button", { name: "Batal" }).click();
		await moveUp(page, `Naikkan ${history}`, getReorderQuickLinksUrl());
		await expect(
			page.getByRole("button", { name: `Naikkan ${seededLinks[0]}` }),
		).toBeDisabled();
		const links = await page.request.get("/api/public/quick-links");
		expect(links.ok()).toBeTruthy();
		expect(
			((await links.json()) as { label: string; target: string }[]).map((l) => [
				l.label,
				l.target,
			]),
		).toEqual([
			...SEED.quickLinks.map((link) => [link.label, link.target]),
			[history, "/halaman/sejarah"],
			[news, "/berita"],
		]);
	});

	test("both screens have no axe violations with a dialog open", async ({
		page,
	}) => {
		const api = await arrange(page.request);
		const name = `Koperasi Maju ${tag()}`;
		await api.post(getCreatePartnerUrl(), {
			name,
			logo_asset_id: (await aPhoto(api)).id,
		});
		await api.post(getCreateQuickLinkUrl(), {
			label: `Berita ${tag()}`,
			target: "/berita",
		});

		await page.goto(PARTNERS);
		await expect(page.getByAltText(`Logo ${name}`)).toBeVisible();
		await page.getByRole("button", { name: "Tambah mitra" }).click();
		await expect(page.getByRole("dialog")).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);
		await page.keyboard.press("Escape");
		await page.goto(QUICK_LINKS);
		await expect(page.getByRole("cell", { name: "/berita" })).toBeVisible();
		await page.getByRole("button", { name: "Tambah tautan" }).click();
		await expect(page.getByRole("dialog")).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);
	});
});

test.describe("home hero and head's welcome", () => {
	const HERO = "/admin/situs/hero";
	const WELCOME = "/admin/situs/sambutan";

	async function setWelcome(api: Api, text: string | null) {
		const current = await api.get<HeadsWelcome>(getGetHeadsWelcomeUrl());
		await api.put(getPutHeadsWelcomeUrl(), {
			text,
			portrait_asset_id: null,
			updated_at: current.updated_at,
		});
	}

	test("the hero button needs both parts and the saved hero is public", async ({
		page,
	}) => {
		const heading = `Selamat datang ${tag()}`;
		await setHero(await arrange(page.request));
		await page.goto(HERO);
		await expect(
			page.getByRole("heading", { name: "Foto pembuka", level: 1 }),
		).toBeVisible();
		await page.getByLabel("Judul", { exact: true }).fill(heading);
		await page.getByLabel("Teks tombol").fill("Profil");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		// The same copy also shows as a toast, so look at the field's own error.
		await expect(
			page.locator('[data-slot="field-error"]').filter({
				hasText: "Isi teks tombol dan tujuannya, atau kosongkan keduanya.",
			}),
		).toBeVisible();

		await page.getByLabel("Tujuan tombol").fill("/halaman/profil");
		await page.getByLabel("Subjudul").fill("Desa yang rukun.");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(page.getByText("Foto pembuka disimpan.")).toBeVisible();

		const village = await page.request.get("/api/public/village");
		expect(village.ok()).toBeTruthy();
		const { home_hero: hero } = (await village.json()) as {
			home_hero: {
				heading: string;
				lead: string;
				button: { label: string; target: string };
			};
		};
		expect(hero.heading).toBe(heading);
		expect(hero.lead).toBe("Desa yang rukun.");
		expect(hero.button).toEqual({ label: "Profil", target: "/halaman/profil" });
	});

	test("welcome warns when the head's tenure has ended", async ({ page }) => {
		const api = await arrange(page.request);
		const positions = await api.get<PositionDetail[]>(getListPositionsUrl());
		const head = positions.find((p) => p.kind === "village_head");
		expect(head, "the village head Position").toBeDefined();
		// The site seed gives the village an active head; end that Tenure for this
		// scenario and reopen it at the end, so the seed is as it was found.
		const active = await api.get<TenureDetail[]>(
			getListTenuresUrl({ status: "active" }),
		);
		const seeded = active.find((entry) => entry.position.id === head?.id);
		expect(seeded, "the seeded head's Tenure").toBeDefined();
		const id = seeded?.id ?? "";
		// There is a warning only about a text that is there to sign.
		await setWelcome(api, SEED.welcome.paragraphs.join("\n\n"));
		await api.post(getEndTenureUrl(id), { ends_on: "2024-12-31" });
		try {
			const { signer, warning } = await api.get<HeadsWelcome>(
				getGetHeadsWelcomeUrl(),
			);
			expect(warning).toBe("head_tenure_ended");
			// The latest ended Tenure signs, not the former head's earlier one.
			expect(signer?.name).toBe(SEED.government.head.name);

			await page.goto(WELCOME);
			await expect(
				page.getByRole("heading", { name: "Sambutan Kepala Desa", level: 1 }),
			).toBeVisible();
			const alert = page.getByRole("alert").filter({
				hasText: "Sambutan Kepala Desa perlu diperbarui",
			});
			await expect(alert).toBeVisible();
			await expect(alert).toContainText(
				`Teks masih ditandatangani ${signer?.name}, yang masa jabatannya berakhir`,
			);
			await expect(
				page.getByText(`Penanda tangan: ${signer?.name} · Kepala Desa`),
			).toBeVisible();
		} finally {
			await api.patch(getUpdateTenureUrl(id), { ends_on: null });
		}
	});

	test("the welcome is saved and read publicly", async ({ page }) => {
		const thanks = `Terima kasih ${tag()}.`;
		await setWelcome(await arrange(page.request), null);
		await page.goto(WELCOME);
		await page
			.getByLabel("Sambutan", { exact: true })
			.fill(`Salam sejahtera.\n\n${thanks}`);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(page.getByText("Sambutan disimpan.")).toBeVisible();
		const welcome = await page.request.get("/api/public/welcome");
		expect(welcome.ok()).toBeTruthy();
		const body = (await welcome.json()) as { paragraphs: string[] };
		expect(body.paragraphs).toEqual(["Salam sejahtera.", thanks]);
	});

	test("both screens have no axe violations", async ({ page }) => {
		const api = await arrange(page.request);
		await setHero(api, {
			button_label: "Profil",
			button_target: "/halaman/profil",
		});
		await setWelcome(api, SEED.welcome.paragraphs.join("\n\n"));
		for (const path of [HERO, WELCOME]) {
			await page.goto(path);
			await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
			await expect(page.locator('[data-slot="skeleton"]'), path).toHaveCount(0);
			expect((await analyzeAxe(page)).violations, path).toEqual([]);
		}
	});
});

// A News Post by the shared writer, waiting for a publisher.
async function aPendingPost(title: string) {
	const writer = await sessionApi("writer");
	await submit(writer, await aNewsPost(writer, title));
	await writer.context.dispose();
}

test.describe("dashboard", () => {
	test("dashboard shows pending content", async ({ page, browser }) => {
		const title = `Berita dari dasbor ${tag()}`;
		const api = await arrange(page.request);
		// A writer of the test's own, so its own card can be counted exactly.
		const context = await browser.newContext({
			storageState: ANONYMOUS,
			viewport: DESKTOP,
		});
		await aSignedInUser(context.request, api, ADMIN_PASSWORD, [
			"content.write",
		]);
		const writer = await context.newPage();
		await writer.goto("/admin/situs/berita/baru");
		await writer.getByLabel("Judul", { exact: true }).fill(title);
		await writer.getByRole("textbox", { name: "Isi" }).fill("Isi berita.");
		await writer.locator('input[type="file"]').first().setInputFiles(PHOTO);
		await expect(writer.getByAltText("Foto sampul saat ini")).toBeVisible();
		await writer.getByLabel("Keterangan foto").fill("Sawah");
		await writer.getByRole("button", { name: "Ajukan" }).click();
		await expect(writer).toHaveURL(ID_PATH);

		// The contributor's own card counts it.
		await writer.goto("/admin");
		const card = writer.getByRole("region", { name: "Konten saya" });
		await expect(card.getByRole("term")).toHaveText([
			"Draf",
			"Diajukan, menunggu terbit",
		]);
		await expect(card.getByRole("definition")).toHaveText(["0", "1"]);
		// Publishing is not theirs, so nothing is listed for them to publish.
		await expect(
			writer.getByRole("link", { name: /^\d+ berita$/ }),
		).toHaveCount(0);
		await context.close();

		// Other specs submit posts at the same time, so no total is exact: what
		// the dashboard counts is what the list of submitted posts holds, and
		// this post is in it. Read until both answers are of the same moment.
		await expect(async () => {
			const { pending_content: pending } = await api.get<Dashboard>(
				getGetDashboardUrl(),
			);
			const submitted = await api.get<ContentList>(
				getListContentUrl({ kind: "news_post", status: "submitted" }),
			);
			expect(
				pending?.by_kind.find((entry) => entry.kind === "news_post")?.count,
			).toBe(submitted.total);
		}).toPass({ timeout: 10_000 });
		const own = await api.get<ContentList>(
			getListContentUrl({
				kind: "news_post",
				status: "submitted",
				q: title,
			}),
		);
		expect(own.total).toBe(1);

		await page.goto("/admin");
		await page
			.getByRole("region", { name: "Perlu ditindak" })
			.getByRole("link", { name: /^\d+ berita$/ })
			.click();
		await expect(page).toHaveURL(/\/admin\/situs\/berita\?tab=submitted$/);
		await expect(
			page.getByRole("tab", { name: /^Diajukan/, selected: true }),
		).toBeVisible();
		await expect(page.getByText(title)).toBeVisible();
	});

	test("the dashboard has no axe violations", async ({ page }) => {
		// So the list of what waits, with its links, is among what is checked.
		await aPendingPost(`Berita menunggu terbit ${tag()}`);
		await page.goto("/admin");
		await expect(
			page.getByRole("heading", { name: /^Selamat datang, / }),
		).toBeVisible();
		await expect(
			page.getByRole("link", { name: /^\d+ berita$/ }),
		).toBeVisible();
		await expect(page.getByText("Perubahan terbaru")).toBeVisible();
		expect((await analyzeAxe(page)).violations).toEqual([]);
	});
});

test.describe("editor accessibility", () => {
	test("the new-item screens have no axe violations", async ({ page }) => {
		for (const kind of [
			"berita",
			"pengumuman",
			"agenda",
			"halaman",
			"galeri",
		]) {
			const path = `/admin/situs/${kind}/baru`;
			await page.goto(path);
			await expect(page.getByLabel("Judul", { exact: true })).toBeVisible();
			// An album gets its photos before it can be published.
			await expect(
				page.getByRole("button", {
					name: kind === "galeri" ? "Lanjut tambah foto" : "Terbitkan",
				}),
			).toBeVisible();
			// The rich text editor loads after the form.
			if (kind !== "galeri") {
				await expect(page.getByRole("textbox", { name: "Isi" })).toBeVisible();
			}
			expect((await analyzeAxe(page)).violations, path).toEqual([]);
		}
	});

	test("the read-only editor has no axe violations", async ({
		page,
		browser,
	}) => {
		const title = `Berita hanya untuk dibaca ${tag()}`;
		const api = await arrange(page.request);
		const post = await publish(api, await aNewsPost(api, title));

		// The shared writer cannot publish, so cannot edit a published post.
		const context = await browser.newContext({
			storageState: sessionFile("writer"),
			viewport: DESKTOP,
		});
		const reader = await context.newPage();
		await reader.goto(`/admin/situs/berita/${post.id}`);
		await expect(reader.getByLabel("Judul", { exact: true })).toHaveValue(
			title,
		);
		await expect(reader.getByText(`Isi ${title}.`)).toBeVisible();
		await expect(reader.getByRole("button", { name: "Terbitkan" })).toHaveCount(
			0,
		);
		await expect(reader.getByRole("button", { name: "Simpan" })).toHaveCount(0);
		expect((await analyzeAxe(reader)).violations).toEqual([]);
		await context.close();
	});
});
