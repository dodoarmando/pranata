import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
	type APIRequestContext,
	type APIResponse,
	type Browser,
	type BrowserContext,
	expect,
	type Page,
	request,
	test,
} from "@playwright/test";
import exifr from "exifr";
import { analyzeAxe } from "./axe";
import { SEED } from "./seed/site-seed";
import {
	ADMIN_PASSWORD,
	ADMIN_USERNAME,
	accessLink,
	ORIGIN,
	OVERVIEW_TEXT,
} from "./stack";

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

interface Variant {
	url: string;
	width: number;
}

test.use({ viewport: { width: 390, height: 844 } });
test.describe.configure({ mode: "serial" });

async function signIn(page: Page) {
	await page.goto("/masuk");
	await page.getByLabel("Nama pengguna").fill(ADMIN_USERNAME);
	await page.getByLabel("Kata sandi", { exact: true }).fill(ADMIN_PASSWORD);
	await page.getByRole("button", { name: "Masuk", exact: true }).click();
	await expect(page).toHaveURL(/\/admin$/);
}

// A second, independent session over the API only (its own cookie jar).
async function apiSession(): Promise<{
	api: APIRequestContext;
	csrf: string;
}> {
	const api = await request.newContext({
		baseURL: ORIGIN,
		ignoreHTTPSErrors: true,
	});
	const login = await api.post("/api/auth/login", {
		data: { username: ADMIN_USERNAME, password: ADMIN_PASSWORD },
	});
	expect(login.ok()).toBeTruthy();
	const { csrf_token: csrf } = (await login.json()) as { csrf_token: string };
	return { api, csrf };
}

async function overviewEditor(page: Page) {
	const editor = page.getByRole("textbox", { name: "Gambaran umum" });
	await editor.click();
	return editor;
}

// D-12: the very next anonymous request after a successful save is fresh. No
// polling: the API purges before it answers the PUT. The web cache TTL is 300 s
// and `/` was cached by earlier requests (stack.sh's readiness check, the
// previous test), so without the purge this would read the stale page.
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
	let context: BrowserContext;
	let page: Page;

	test.beforeAll(async ({ browser }: { browser: Browser }) => {
		context = await browser.newContext({
			viewport: { width: 390, height: 844 },
		});
		page = await context.newPage();
	});

	test.afterAll(async () => {
		await context.close();
	});

	test("access link → set password → sign in", async () => {
		await page.goto(accessLink());
		await expect(
			page.getByRole("heading", { name: "Atur kata sandi" }),
		).toBeVisible();
		// The token must leave the address bar as soon as it is read.
		await expect(page).toHaveURL(/\/akses$/);

		await page.getByLabel("Kata sandi baru").fill(ADMIN_PASSWORD);
		await page.getByLabel("Ulangi kata sandi").fill(ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(page).toHaveURL(/\/masuk$/);

		await page.getByLabel("Nama pengguna").fill(ADMIN_USERNAME);
		await page.getByLabel("Kata sandi", { exact: true }).fill(ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(page).toHaveURL(/\/admin$/);
	});

	test("second use of access link shows expiry message", async ({
		browser,
	}) => {
		const stranger = await browser.newContext({ ignoreHTTPSErrors: true });
		const other = await stranger.newPage();
		await other.goto(accessLink());
		await other.getByLabel("Kata sandi baru").fill("another-password-456");
		await other.getByLabel("Ulangi kata sandi").fill("another-password-456");
		await other.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(other.getByRole("alert")).toHaveText(EXPIRED);
		await stranger.close();
	});

	test("link and video dialogs do not save", async () => {
		const puts: string[] = [];
		page.on("request", (req) => {
			if (req.method() === "PUT") puts.push(req.url());
		});
		await page.goto("/admin/desa/profil");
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

		// Give a stray autosave time to fire before asserting it did not.
		await page.waitForTimeout(1500);
		expect(puts).toEqual([]);
		page.removeAllListeners("request");
	});

	test("edit overview with tiptap and save", async ({ browser }) => {
		// The page is cached before the save, so the purge has work to do.
		const visitor = await browser.newContext({ ignoreHTTPSErrors: true });
		await visitor.request.get(ORIGIN);
		const cached = await visitor.request.get(ORIGIN);
		expect(cached.headers()["x-cache"]).toBe("HIT");

		await page.goto("/admin/desa/profil");
		await overviewEditor(page);
		await page.keyboard.type(OVERVIEW_TEXT);
		const saved = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await saved;
		await expect(page.getByText("Profil desa disimpan.")).toBeVisible();

		// A visitor sees it at once: the save purged the cached page.
		const fresh = await expectHomeToContain(visitor.request, OVERVIEW_TEXT);
		// The purge emptied the cache, so this one was rendered, not replayed.
		expect(fresh.headers()["x-cache"]).toBe("MISS");
		const home = await visitor.newPage();
		await home.goto(ORIGIN);
		await expect(home.getByRole("heading", { level: 1 })).toHaveText(
			SEED.hero.heading,
		);
		// The home page has no overview section (D-58); it describes the page.
		await expect(home.locator('meta[name="description"]')).toHaveAttribute(
			"content",
			new RegExp(OVERVIEW_TEXT),
		);
		await visitor.close();
	});

	test("stale profile offers keep or discard", async () => {
		const FIRST = " Tambahan pertama.";
		const SECOND = " Tambahan kedua.";
		const appendOverview = async (view: Page, text: string) => {
			await overviewEditor(view);
			await view.keyboard.press("ControlOrMeta+End");
			await view.keyboard.type(text);
		};
		const firstPage = page;
		const secondPage = await context.newPage();
		await firstPage.goto("/admin/desa/profil");
		await secondPage.goto("/admin/desa/profil");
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
		const visitor = await context.browser()?.newContext({
			ignoreHTTPSErrors: true,
		});
		if (!visitor) throw new Error("no browser");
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

	test("upload phone photo", async ({ browser }) => {
		await page.goto("/admin/situs/hero");
		await page.locator('input[type="file"]').setInputFiles(PHOTO);
		await expect(page.getByText("Selesai")).toBeVisible({ timeout: 45_000 });
		await expect(page.getByAltText("Foto hero saat ini")).toBeVisible();
		const saved = page.waitForResponse(
			(res) => res.request().method() === "PUT" && res.status() === 200,
		);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await saved;

		const visitor = await browser.newContext({ ignoreHTTPSErrors: true });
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

	test("original with GPS is stripped by the server", async () => {
		// The browser already re-encodes big photos, which drops EXIF. Send the
		// untouched original straight to the API to prove the server does it too.
		const original = readFileSync(PHOTO);
		expect(await exifr.gps(original)).toBeDefined();

		const { api, csrf } = await apiSession();
		const created = await api.post("/api/admin/media", {
			headers: { "x-csrf-token": csrf },
			multipart: {
				kind: "image",
				file: {
					name: "gps-photo.jpg",
					mimeType: "image/jpeg",
					buffer: original,
				},
			},
		});
		expect(created.ok()).toBeTruthy();
		const { id } = (await created.json()) as { id: string };
		await expect
			.poll(
				async () =>
					(
						(await (await api.get(`/api/admin/media/${id}`)).json()) as {
							status: string;
						}
					).status,
				{ timeout: 45_000 },
			)
			.toBe("ready");
		const asset = (await (await api.get(`/api/admin/media/${id}`)).json()) as {
			variants: Variant[];
		};
		const variant = largestVariant(asset.variants);
		const bytes = await (await api.get(variant.url)).body();
		await expectNoExif(bytes);
		await api.dispose();
	});

	test("heic upload shows indonesian error", async () => {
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

	test("an expired session returns to sign-in", async ({ browser }) => {
		const fresh = await browser.newContext({
			viewport: { width: 390, height: 844 },
		});
		const other = await fresh.newPage();
		await signIn(other);
		await other.goto("/admin/desa/profil");
		await other.getByRole("textbox", { name: "Gambaran umum" }).click();
		await other.keyboard.type(" x");
		// The server forgets the session (cookie gone), as after expiry.
		await fresh.clearCookies();
		await other.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(other).toHaveURL(/\/masuk\?ke=/);
		await expect(other.getByLabel("Nama pengguna")).toBeVisible();
		await fresh.close();
	});

	test("expired session keeps the draft", async ({ browser }) => {
		const DRAFT_TEXT = " Catatan yang belum tersimpan.";
		const fresh = await browser.newContext({
			viewport: { width: 390, height: 844 },
		});
		const other = await fresh.newPage();
		await signIn(other);
		await other.goto("/admin/desa/profil");
		await overviewEditor(other);
		await other.keyboard.press("ControlOrMeta+End");
		await other.keyboard.type(DRAFT_TEXT);
		// The draft is written at most once a second.
		await other.waitForTimeout(1500);
		await fresh.clearCookies();
		await other.reload();
		await expect(other).toHaveURL(/\/masuk\?ke=/);

		await other.getByLabel("Nama pengguna").fill(ADMIN_USERNAME);
		await other.getByLabel("Kata sandi", { exact: true }).fill(ADMIN_PASSWORD);
		await other.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(other).toHaveURL(/\/admin\/desa\/profil$/);
		await expect(
			other.getByText("Ada perubahan yang belum tersimpan dari"),
		).toBeVisible();
		// Someone else saves after the draft was written, before it is restored.
		const { api, csrf } = await apiSession();
		const current = (await (
			await api.get("/api/admin/village/profile")
		).json()) as {
			overview?: unknown;
			updated_at: string;
		};
		const bump = await api.put("/api/admin/village/profile", {
			headers: { "x-csrf-token": csrf },
			data: {
				overview: current.overview ?? null,
				vision: `Visi dari sesi lain ${Date.now()}.`,
				missions: [],
				rpjmdes: null,
				updated_at: current.updated_at,
			},
		});
		expect(bump.ok()).toBeTruthy();
		await api.dispose();

		await other.getByRole("button", { name: "Pulihkan" }).click();
		await expect(
			other.getByRole("textbox", { name: "Gambaran umum" }),
		).toContainText(DRAFT_TEXT.trim());
		await expect(
			other.getByText("Ada perubahan yang belum tersimpan dari"),
		).toHaveCount(0);
		// The restored draft keeps its own token, so saving it is refused.
		await other.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(
			other.getByRole("dialog", { name: "Data sudah diubah orang lain" }),
		).toBeVisible();
		await fresh.close();
	});

	test("admin pages have no axe violations", async () => {
		for (const path of ["/admin", "/admin/desa/profil", "/admin/situs/hero"]) {
			await page.goto(path);
			await expect(
				page.getByRole("heading", { level: 2 }).first(),
			).toBeVisible();
			const result = await analyzeAxe(page);
			expect(result.violations, path).toEqual([]);
		}
		// 390 px is the phone layout, 1280 px shows the sign-in carousel.
		for (const width of [390, 1280]) {
			for (const path of ["/masuk", "/akses"]) {
				const anonymous = await context.browser()?.newContext({
					ignoreHTTPSErrors: true,
					viewport: { width, height: 844 },
				});
				const view = await anonymous?.newPage();
				if (!view || !anonymous) throw new Error("no browser");
				await view.goto(path);
				await view.waitForLoadState("networkidle");
				const result = await analyzeAxe(view);
				expect(result.violations, `${path} at ${width}px`).toEqual([]);
				await anonymous.close();
			}
		}
	});
});
