import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
	type APIRequestContext,
	type APIResponse,
	expect,
	type Page,
	test,
} from "@playwright/test";
import exifr from "exifr";
import type { Profile } from "../src/api/generated/model";
import {
	getGetVillageProfileUrl,
	getPutVillageProfileUrl,
} from "../src/api/generated/village/village";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	type Api,
	aLinkedUser,
	anAsset,
	arrange,
	redeem,
	sessionFile,
	setHero,
	setVillageProfile,
	tag,
} from "./helpers/arrange";
import { doc } from "./seed/site-seed";
import { ORIGIN, OVERVIEW_TEXT } from "./stack";

const PHOTO = resolve(import.meta.dirname, "fixtures/gps-photo.jpg");
const EXPIRED =
	"Tautan ini sudah tidak berlaku. Minta tautan baru kepada Administrator.";
const HEIC_ERROR = "Format foto tidak didukung. Gunakan JPEG, PNG, atau WebP.";
// An `ftyp` box with a HEIC brand: what an iPhone photo starts with.
const FAKE_HEIC = Buffer.concat([
	Buffer.from([0, 0, 0, 24]),
	Buffer.from("ftypheic"),
	Buffer.alloc(4),
	Buffer.from("mif1heic"),
]);
const PROFILE = "/admin/desa/profil";
// Where the profile screen keeps unsaved text in the browser.
const DRAFT_KEY = "pranata:draft:profil:desa";
const { username: ADMIN_USERNAME, password: ADMIN_PASSWORD } =
	ADMINISTRATORS.profile;

interface Variant {
	url: string;
	width: number;
}

// Every test starts signed in as the first Administrator (auth.setup.ts) and
// sets up what it reads, so none depends on another. A test that needs nobody
// signed in opens a context with `storageState: ANONYMOUS`.
test.use({
	viewport: { width: 390, height: 844 },
	storageState: sessionFile("profile"),
});

// Puts `text` in the overview, or empties it. Keeps the rest of the profile.
async function setOverview(api: Api, text: string | null) {
	const current = await api.get<Profile>(getGetVillageProfileUrl());
	await api.put(getPutVillageProfileUrl(), {
		overview: text === null ? null : doc(text),
		vision: current.vision ?? null,
		missions: current.missions,
		rpjmdes: current.rpjmdes ?? null,
		updated_at: current.updated_at,
	});
}

async function overviewEditor(page: Page) {
	const editor = page.getByRole("textbox", { name: "Gambaran umum" });
	await editor.click();
	return editor;
}

// D-12: the very next anonymous request after a successful save is fresh. No
// polling: the API purges before it answers the PUT. The web cache TTL is 300 s
// and each caller has read `/` before the save, so without the purge this would
// read the stale page.
async function expectHomeToContain(
	visitor: APIRequestContext,
	text: string,
): Promise<APIResponse> {
	const response = await visitor.get(ORIGIN);
	expect(
		await response.text(),
		`the next request after saving should show "${text}"`,
	).toContain(text);
	return response;
}

function largestVariant(variants: Variant[]): Variant {
	const sorted = [...variants].sort((a, b) => a.width - b.width);
	return sorted[sorted.length - 1] as Variant;
}

// Lists the chunk ids of a WebP (RIFF) file, e.g. VP8X, EXIF, XMP, VP8.
function webpChunks(bytes: Buffer): string[] {
	const ids: string[] = [];
	let offset = 12;
	while (offset + 8 <= bytes.length) {
		ids.push(bytes.toString("ascii", offset, offset + 4).trim());
		offset +=
			8 + bytes.readUInt32LE(offset + 4) + (bytes.readUInt32LE(offset + 4) % 2);
	}
	return ids;
}

// The variants are WebP, which exifr cannot read, so exifr covers whatever it
// understands (and JPEG/PNG should the format change) and the RIFF chunk list
// covers WebP: there must be no EXIF or XMP chunk at all.
async function expectNoExif(bytes: Buffer) {
	if (bytes.toString("ascii", 0, 4) === "RIFF") {
		expect(bytes.toString("ascii", 8, 12)).toBe("WEBP");
		const chunks = webpChunks(bytes);
		expect(chunks).not.toContain("EXIF");
		expect(chunks).not.toContain("XMP");
	}
	const tags = await exifr.parse(bytes, true).catch(() => undefined);
	expect(await exifr.gps(bytes).catch(() => undefined)).toBeUndefined();
	expect(tags?.GPSLatitude).toBeUndefined();
	expect(tags?.Make).toBeUndefined();
}

test.describe("admin profile", () => {
	test("access link → set password → sign in", async ({ browser, request }) => {
		const user = await aLinkedUser(await arrange(request), ADMIN_PASSWORD, [
			"content.write",
		]);
		const password = `${user.username}-password-123`;
		const context = await browser.newContext({ storageState: ANONYMOUS });
		const page = await context.newPage();
		await page.goto(user.link);
		await expect(
			page.getByRole("heading", { name: "Atur kata sandi" }),
		).toBeVisible();
		// The token must leave the address bar as soon as it is read.
		await expect(page).toHaveURL(/\/akses$/);

		await page.getByLabel("Kata sandi baru").fill(password);
		await page.getByLabel("Ulangi kata sandi").fill(password);
		await page.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(page).toHaveURL(/\/masuk$/);

		await page.getByLabel("Nama pengguna").fill(user.username);
		await page.getByLabel("Kata sandi", { exact: true }).fill(password);
		await page.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(page).toHaveURL(/\/admin$/);
		await context.close();
	});

	test("second use of access link shows expiry message", async ({
		browser,
		request,
	}) => {
		const user = await aLinkedUser(await arrange(request), ADMIN_PASSWORD, [
			"content.write",
		]);
		const stranger = await browser.newContext({ storageState: ANONYMOUS });
		const first = await redeem(
			stranger.request,
			user.link,
			`${user.username}-password-123`,
		);
		expect(first.status(), "the first use").toBe(204);
		const other = await stranger.newPage();
		await other.goto(user.link);
		await other.getByLabel("Kata sandi baru").fill("another-password-456");
		await other.getByLabel("Ulangi kata sandi").fill("another-password-456");
		await other.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(other.getByRole("alert")).toHaveText(EXPIRED);
		await stranger.close();
	});

	test("link and video dialogs do not save", async ({ page }) => {
		await setOverview(await arrange(page.request), null);
		const puts: string[] = [];
		page.on("request", (req) => {
			if (req.method() === "PUT") puts.push(req.url());
		});
		await page.goto(PROFILE);
		const editor = await overviewEditor(page);
		await page.keyboard.type("Kunjungi situs resmi desa");
		await page.keyboard.press("ControlOrMeta+A");

		await page.getByRole("button", { name: "Tautan" }).click();
		await page.getByLabel("Alamat tautan").fill("https://example.org/desa");
		await page.getByRole("button", { name: "Terapkan" }).click();
		await expect(editor.locator("a")).toHaveAttribute(
			"href",
			"https://example.org/desa",
		);

		await page.getByRole("button", { name: "Sisipkan video YouTube" }).click();
		await page
			.getByLabel("Tautan video")
			.fill("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
		await page.getByRole("button", { name: "Sisipkan", exact: true }).click();
		await expect(page.getByRole("dialog")).toHaveCount(0);

		// The screen's one timer writes the local draft, at most once a second,
		// and a save would remove it: once the draft holds the video, a stray
		// save from either dialog has had its chance.
		await expect
			.poll(() => page.evaluate((key) => localStorage.getItem(key), DRAFT_KEY))
			.toContain("dQw4w9WgXcQ");
		// Then save on purpose: a stray PUT would have gone out before this one.
		const saved = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await saved;
		expect(puts).toHaveLength(1);
	});

	test("edit overview with tiptap and save", async ({ browser, page }) => {
		const text = `${OVERVIEW_TEXT} ${tag()}`;
		await setOverview(await arrange(page.request), null);
		// The page is cached before the save, so the purge has work to do.
		const visitor = await browser.newContext({ storageState: ANONYMOUS });
		await visitor.request.get(ORIGIN);
		const cached = await visitor.request.get(ORIGIN);
		expect(cached.headers()["x-cache"]).toBe("HIT");

		await page.goto(PROFILE);
		await overviewEditor(page);
		await page.keyboard.type(text);
		const saved = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await saved;
		await expect(page.getByText("Profil desa disimpan.")).toBeVisible();

		// A visitor sees it at once: the save purged the cached page.
		const fresh = await expectHomeToContain(visitor.request, text);
		// The purge emptied the cache, so this one was rendered, not replayed.
		expect(fresh.headers()["x-cache"]).toBe("MISS");
		const village = await visitor.request.get("/api/public/village");
		const { home_hero: hero } = (await village.json()) as {
			home_hero: { heading: string };
		};
		expect(hero.heading, "a hero heading to look for").toBeTruthy();
		const home = await visitor.newPage();
		await home.goto(ORIGIN);
		await expect(home.getByRole("heading", { level: 1 })).toHaveText(
			hero.heading,
		);
		// The home page has no overview section (D-58); it describes the page.
		await expect(home.locator('meta[name="description"]')).toHaveAttribute(
			"content",
			new RegExp(text),
		);
		await visitor.close();
	});

	test("stale profile offers keep or discard", async ({
		browser,
		context,
		page,
	}) => {
		const suffix = tag();
		const FIRST = ` Tambahan pertama ${suffix}.`;
		const SECOND = ` Tambahan kedua ${suffix}.`;
		await setOverview(await arrange(page.request), null);
		// Cached before the saves, so the purge has work to do.
		const visitor = await browser.newContext({ storageState: ANONYMOUS });
		await visitor.request.get(ORIGIN);
		const appendOverview = async (view: Page, text: string) => {
			await overviewEditor(view);
			await view.keyboard.press("ControlOrMeta+End");
			await view.keyboard.type(text);
		};
		const firstPage = page;
		const secondPage = await context.newPage();
		await firstPage.goto(PROFILE);
		await secondPage.goto(PROFILE);
		await overviewEditor(secondPage);

		// Somebody saves first: a real change, so updated_at moves.
		await appendOverview(firstPage, FIRST);
		const firstSaved = firstPage.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await firstPage
			.getByRole("button", { name: "Simpan", exact: true })
			.click();
		await firstSaved;

		await appendOverview(secondPage, SECOND);
		await secondPage
			.getByRole("button", { name: "Simpan", exact: true })
			.click();
		const dialog = secondPage.getByRole("dialog", {
			name: "Data sudah diubah orang lain",
		});
		await expect(dialog).toBeVisible();
		await expect(
			dialog.getByText(
				"Sejak Anda membuka halaman ini, pengguna lain sudah menyimpan perubahan.",
			),
		).toBeVisible();
		await expect(
			dialog.getByRole("button", { name: "Muat versi terbaru" }),
		).toBeVisible();

		// Keeping my changes refetches the token and saves them.
		const secondSaved = secondPage.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await dialog.getByRole("button", { name: "Simpan perubahan saya" }).click();
		await secondSaved;
		await expect(dialog).toHaveCount(0);
		await expectHomeToContain(visitor.request, SECOND.trim());

		// The first page is now stale: discarding loads what is live instead.
		await appendOverview(firstPage, " Hanya lokal.");
		await firstPage
			.getByRole("button", { name: "Simpan", exact: true })
			.click();
		const staleDialog = firstPage.getByRole("dialog", {
			name: "Data sudah diubah orang lain",
		});
		await expect(staleDialog).toBeVisible();
		await staleDialog
			.getByRole("button", { name: "Muat versi terbaru" })
			.click();
		await expect(staleDialog).toHaveCount(0);
		const editor = firstPage.getByRole("textbox", { name: "Gambaran umum" });
		await expect(editor).toContainText(SECOND.trim());
		await expect(editor).not.toContainText("Hanya lokal.");
		await visitor.close();
		await secondPage.close();
	});

	test("upload phone photo", async ({ browser, page }) => {
		// No photo yet, so the one the page shows afterwards is this upload.
		await setHero(await arrange(page.request));
		// Cached before the save, so the purge has work to do.
		const visitor = await browser.newContext({ storageState: ANONYMOUS });
		await visitor.request.get(ORIGIN);
		await page.goto("/admin/situs/hero");
		await page.locator('input[type="file"]').setInputFiles(PHOTO);
		await expect(page.getByText("Selesai")).toBeVisible({ timeout: 45_000 });
		await expect(page.getByAltText("Foto pembuka saat ini")).toBeVisible();
		const saved = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await saved;

		await expectHomeToContain(visitor.request, "/media/");
		const home = await visitor.newPage();
		await home.goto(ORIGIN);
		const hero = home
			.locator("section", { has: home.getByRole("heading", { level: 1 }) })
			.locator("img[srcset]");
		await expect(hero).toBeVisible();
		const url = await hero.getAttribute("src");
		expect(url).toMatch(/^\/media\//);
		const media = await visitor.request.get(
			new URL(url as string, ORIGIN).href,
		);
		expect(media.status()).toBe(200);
		expect(media.headers()["content-type"]).toMatch(/^image\//);
		expect(media.headers()["cache-control"]).toContain("immutable");
		await expectNoExif(await media.body());
		await visitor.close();
	});

	test("original with GPS is stripped by the server", async ({ request }) => {
		// The browser already re-encodes big photos, which drops EXIF. Send the
		// untouched original straight to the API to prove the server does it too.
		const original = readFileSync(PHOTO);
		expect(await exifr.gps(original)).toBeDefined();

		const asset = await anAsset(await arrange(request), "image", {
			name: "gps-photo.jpg",
			mimeType: "image/jpeg",
			buffer: original,
		});
		const variant = largestVariant(asset.variants);
		const bytes = await (await request.get(variant.url)).body();
		await expectNoExif(bytes);
	});

	test("heic upload shows indonesian error", async ({ page }) => {
		await page.goto("/admin/situs/hero");
		await page.locator('input[type="file"]').setInputFiles({
			name: "foto.heic",
			mimeType: "image/heic",
			buffer: FAKE_HEIC,
		});
		await expect(
			page.getByRole("alert").filter({ hasText: HEIC_ERROR }),
		).toBeVisible();
	});

	// The two below clear their own context's cookie: the server still holds the
	// saved session, which the other tests go on using.
	test("an expired session returns to sign-in", async ({ context, page }) => {
		await page.goto(PROFILE);
		await page.getByRole("textbox", { name: "Gambaran umum" }).click();
		await page.keyboard.type(" x");
		// The server forgets the session (cookie gone), as after expiry.
		await context.clearCookies();
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(page).toHaveURL(/\/masuk\?ke=/);
		await expect(page.getByLabel("Nama pengguna")).toBeVisible();
	});

	test("expired session keeps the draft", async ({
		context,
		page,
		request,
	}) => {
		const DRAFT_TEXT = ` Catatan yang belum tersimpan ${tag()}.`;
		const api = await arrange(request);
		await setOverview(api, null);
		await page.goto(PROFILE);
		await overviewEditor(page);
		await page.keyboard.press("ControlOrMeta+End");
		await page.keyboard.type(DRAFT_TEXT);
		// The draft is written at most once a second.
		await expect
			.poll(() => page.evaluate((key) => localStorage.getItem(key), DRAFT_KEY))
			.toContain(DRAFT_TEXT.trim());
		await context.clearCookies();
		await page.reload();
		await expect(page).toHaveURL(/\/masuk\?ke=/);

		await page.getByLabel("Nama pengguna").fill(ADMIN_USERNAME);
		await page.getByLabel("Kata sandi", { exact: true }).fill(ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(page).toHaveURL(/\/admin\/desa\/profil$/);
		await expect(
			page.getByText("Ada perubahan yang belum tersimpan dari"),
		).toBeVisible();
		// Someone else saves after the draft was written, before it is restored.
		await setVillageProfile(api, {
			vision: `Visi dari sesi lain ${Date.now()}.`,
			missions: [],
			rpjmdes: null,
		});

		await page.getByRole("button", { name: "Pulihkan" }).click();
		await expect(
			page.getByRole("textbox", { name: "Gambaran umum" }),
		).toContainText(DRAFT_TEXT.trim());
		await expect(
			page.getByText("Ada perubahan yang belum tersimpan dari"),
		).toHaveCount(0);
		// The restored draft keeps its own token, so saving it is refused.
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(
			page.getByRole("dialog", { name: "Data sudah diubah orang lain" }),
		).toBeVisible();
	});

	test("admin pages have no axe violations", async ({ browser, page }) => {
		// A written overview and a hero photo, so the screens are not empty.
		const api = await arrange(page.request);
		await setOverview(api, OVERVIEW_TEXT);
		const photo = await anAsset(api, "image", {
			name: "gps-photo.jpg",
			mimeType: "image/jpeg",
			buffer: readFileSync(PHOTO),
		});
		await setHero(api, { photo_asset_id: photo.id });
		for (const path of ["/admin", PROFILE, "/admin/situs/hero"]) {
			await page.goto(path);
			await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
			await expect(page.locator('[data-slot="skeleton"]'), path).toHaveCount(0);
			const result = await analyzeAxe(page);
			expect(result.violations, path).toEqual([]);
		}
		// 390 px is the phone layout, 1280 px shows the sign-in carousel.
		for (const width of [390, 1280]) {
			for (const path of ["/masuk", "/akses"]) {
				const anonymous = await browser.newContext({
					storageState: ANONYMOUS,
					viewport: { width, height: 844 },
				});
				const view = await anonymous.newPage();
				await view.goto(path);
				await view.waitForLoadState("networkidle");
				const result = await analyzeAxe(view);
				expect(result.violations, `${path} at ${width}px`).toEqual([]);
				await anonymous.close();
			}
		}
	});
});
