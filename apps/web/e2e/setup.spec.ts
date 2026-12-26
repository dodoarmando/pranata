import {
	type Browser,
	type BrowserContext,
	expect,
	type Page,
	request,
	test,
} from "@playwright/test";
import { analyzeAxe } from "./axe";
import {
	NOINIT_ORIGIN,
	SETUP_ADMIN_PASSWORD,
	SETUP_ADMIN_USERNAME,
	setupAdminAccessLink,
	stackScript,
	VILLAGE_HEADING,
} from "./stack";

// The Setup Wizard runs against the --no-init pod: it has an Administrator and
// no Village. D-06: the first Administrator often opens the Access Link on a
// phone, so everything here is 390x844.
const FIXTURE_CODE = "14.05.03.2002";
const TOAST = "Desa siap. Lengkapi pengaturan desa.";
const ALREADY = "Desa sudah disiapkan.";

test.use({ baseURL: NOINIT_ORIGIN, viewport: { width: 390, height: 844 } });
test.describe.configure({ mode: "serial" });

// Checks the code and moves to step 2.
async function checkCode(page: Page, code: string) {
	await page.getByLabel("Kode desa").fill(code);
	await page.getByRole("button", { name: "Periksa" }).click();
}

// Walks a fresh wizard to step 3 ("Periksa kembali").
async function reachSummary(page: Page, term: string, hasRw: boolean) {
	await page.goto("/admin/siapkan");
	await checkCode(page, FIXTURE_CODE);
	await page.getByRole("button", { name: "Lanjut" }).click();
	await page.getByRole("button", { name: term, exact: true }).click();
	await expect(page.getByLabel("Sebutan wilayah di bawah desa")).toHaveValue(
		term,
	);
	if (!hasRw) {
		await page.getByRole("checkbox", { name: "Desa memakai RW" }).click();
	}
	await page.getByRole("button", { name: "Lanjut" }).click();
	await expect(
		page.getByRole("heading", { name: "Periksa kembali" }),
	).toBeVisible();
}

test.describe("setup wizard", () => {
	let context: BrowserContext;
	let page: Page;
	let secondTab: Page;

	test.beforeAll(async ({ browser }: { browser: Browser }) => {
		test.setTimeout(240_000);
		stackScript("up", true);
		context = await browser.newContext({
			baseURL: NOINIT_ORIGIN,
			ignoreHTTPSErrors: true,
			viewport: { width: 390, height: 844 },
		});
		page = await context.newPage();
	});

	// The pod stays up: fresh-site.spec.ts checks the new Village's public
	// site after every chromium spec and takes it down (`just e2e` also does).
	test.afterAll(async () => {
		await context.close();
	});

	test("shows unprepared message before init", async ({ request }) => {
		const res = await request.get(NOINIT_ORIGIN);
		expect(res.status()).toBe(503);
		expect(await res.text()).toContain("Situs desa belum disiapkan.");
	});

	test("the first administrator is sent to the setup wizard", async () => {
		await page.goto(setupAdminAccessLink());
		await page.getByLabel("Kata sandi baru").fill(SETUP_ADMIN_PASSWORD);
		await page.getByLabel("Ulangi kata sandi").fill(SETUP_ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(page).toHaveURL(/\/masuk$/);
		await page.getByLabel("Nama pengguna").fill(SETUP_ADMIN_USERNAME);
		await page
			.getByLabel("Kata sandi", { exact: true })
			.fill(SETUP_ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(page).toHaveURL(/\/admin\/siapkan$/);

		await page.goto("/admin/desa/profil");
		await expect(page).toHaveURL(/\/admin\/siapkan$/);
		await expect(page.getByRole("link", { name: /Beranda/ })).toHaveCount(0);
	});

	test("an unknown code shows the dataset message", async () => {
		await page.goto("/admin/siapkan");
		await checkCode(page, "0000000000");
		await expect(page.getByRole("alert")).toContainText(
			"Kode desa tidak ditemukan",
		);
	});

	test("wizard without village.manage shows only the message", async ({
		browser,
	}) => {
		const password = "tamu-password-123";
		const api = await request.newContext({
			baseURL: NOINIT_ORIGIN,
			ignoreHTTPSErrors: true,
		});
		const login = await api.post("/api/auth/login", {
			data: { username: SETUP_ADMIN_USERNAME, password: SETUP_ADMIN_PASSWORD },
		});
		expect(login.ok()).toBeTruthy();
		const { csrf_token: csrf } = (await login.json()) as { csrf_token: string };
		const headers = { "x-csrf-token": csrf };
		const sudo = await api.post("/api/auth/sudo", {
			headers,
			data: { password: SETUP_ADMIN_PASSWORD },
		});
		expect(sudo.ok()).toBeTruthy();
		const role = await api.post("/api/admin/roles", {
			headers,
			data: { name: "Peninjau Log", permissions: ["audit.read"] },
		});
		expect(role.ok()).toBeTruthy();
		const { id } = (await role.json()) as { id: string };
		const created = await api.post("/api/admin/users", {
			headers,
			data: { display_name: "Tamu", username: "tamu", role_id: id },
		});
		expect(created.ok()).toBeTruthy();
		const { access_link } = (await created.json()) as {
			access_link: { url: string };
		};
		await api.dispose();

		const guest = await browser.newContext({
			baseURL: NOINIT_ORIGIN,
			ignoreHTTPSErrors: true,
			viewport: { width: 390, height: 844 },
		});
		const guestPage = await guest.newPage();
		await guestPage.goto(`/akses${new URL(access_link.url).hash}`);
		await guestPage.getByLabel("Kata sandi baru").fill(password);
		await guestPage.getByLabel("Ulangi kata sandi").fill(password);
		await guestPage.getByRole("button", { name: "Simpan kata sandi" }).click();
		await expect(guestPage).toHaveURL(/\/masuk$/);
		await guestPage.getByLabel("Nama pengguna").fill("tamu");
		await guestPage.getByLabel("Kata sandi", { exact: true }).fill(password);
		await guestPage.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(guestPage).toHaveURL(/\/admin\/siapkan$/);

		await expect(guestPage.getByRole("alert")).toHaveText(
			"Desa belum disiapkan. Minta Administrator menyelesaikan penyiapan.",
		);
		await expect(guestPage.getByLabel("Kode desa")).toHaveCount(0);
		await expect(guestPage.getByText(/^Langkah /)).toHaveCount(0);
		await guest.close();
	});

	test("each step focuses its heading", async () => {
		await page.goto("/admin/siapkan");
		await checkCode(page, FIXTURE_CODE);
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(page.getByRole("heading", { name: "Wilayah" })).toBeFocused();
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(
			page.getByRole("heading", { name: "Periksa kembali" }),
		).toBeFocused();
		await page.getByRole("button", { name: "Kembali" }).click();
		await expect(page.getByRole("heading", { name: "Wilayah" })).toBeFocused();
		await page.getByRole("button", { name: "Kembali" }).click();
		await expect(
			page.getByRole("heading", { name: "Kode desa" }),
		).toBeFocused();
	});

	test("sign out from the wizard", async () => {
		await page.goto("/admin/siapkan");
		const signOut = page.getByRole("button", { name: "Keluar" });
		await expect(signOut).toBeVisible();
		await checkCode(page, FIXTURE_CODE);
		await expect(signOut).toBeVisible();
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(signOut).toBeVisible();
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(
			page.getByRole("heading", { name: "Periksa kembali" }),
		).toBeVisible();
		await signOut.click();
		await expect(page).toHaveURL(/\/masuk$/);

		await page.getByLabel("Nama pengguna").fill(SETUP_ADMIN_USERNAME);
		await page
			.getByLabel("Kata sandi", { exact: true })
			.fill(SETUP_ADMIN_PASSWORD);
		await page.getByRole("button", { name: "Masuk", exact: true }).click();
		await expect(page).toHaveURL(/\/admin\/siapkan$/);
	});

	test("every wizard step has no axe violations", async () => {
		await page.goto("/admin/siapkan");
		expect((await analyzeAxe(page)).violations, "step 1").toEqual([]);
		await checkCode(page, FIXTURE_CODE);
		await expect(
			page.getByText(`Desa ${VILLAGE_HEADING.slice(5)}`),
		).toBeVisible();
		expect((await analyzeAxe(page)).violations, "step 1 card").toEqual([]);
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(page.getByLabel("Sebutan wilayah di bawah desa")).toHaveValue(
			"Dusun",
		);
		expect((await analyzeAxe(page)).violations, "step 2").toEqual([]);
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(
			page.getByRole("heading", { name: "Periksa kembali" }),
		).toBeVisible();
		expect((await analyzeAxe(page)).violations, "step 3").toEqual([]);
	});

	test("setup creates the village", async ({ request }) => {
		// A second tab opens the wizard while the village does not exist yet.
		secondTab = await context.newPage();
		await secondTab.goto("/admin/siapkan");
		await expect(secondTab.getByLabel("Kode desa")).toBeVisible();

		await reachSummary(page, "Banjar", false);
		await expect(page.getByText("RT saja")).toBeVisible();
		await page.getByRole("button", { name: "Siapkan desa" }).click();
		await expect(page).toHaveURL(/\/admin$/);
		await expect(page.getByText(TOAST)).toBeVisible();

		const home = await request.get(NOINIT_ORIGIN);
		expect(home.status()).toBe(200);
		expect(await home.text()).toContain(VILLAGE_HEADING);
	});

	// This pod runs with PRANATA_RESIDENT_DATA=off (D-65).
	test("nothing about residents shows while the switch is off", async () => {
		await page.goto("/admin");
		await page.getByRole("button", { name: "Buka atau tutup menu" }).click();
		const menu = page.getByRole("dialog");
		await expect(menu.getByRole("button", { name: "Sistem" })).toBeVisible();
		await expect(
			menu.getByRole("button", { name: "Kependudukan" }),
		).toHaveCount(0);

		await page.goto("/admin/sistem/peran");
		await page.getByRole("button", { name: "Tambah peran" }).click();
		await expect(page.getByRole("group", { name: "Sistem" })).toBeVisible();
		await expect(page.getByRole("group", { name: "Kependudukan" })).toHaveCount(
			0,
		);

		await page.goto("/admin/sistem/log-audit");
		await page.getByRole("combobox", { name: "Tindakan" }).click();
		await expect(page.getByRole("option", { name: "Menghapus" })).toBeVisible();
		for (const name of ["Melihat nomor", "Mencetak", "Mengimpor"]) {
			await expect(page.getByRole("option", { name })).toHaveCount(0);
		}

		// Whoever knows the address is told why there is nothing,
		// and nothing about residents is asked of the API.
		const asked: string[] = [];
		page.on("request", (request) => {
			if (request.url().includes("/population/")) asked.push(request.url());
		});
		for (const path of [
			"/admin/kependudukan/data-awal",
			"/admin/kependudukan/data-awal/rt/0199f1c0-0000-7000-8000-000000000000",
		]) {
			await page.goto(path);
			await expect(page.getByRole("alert")).toHaveText(
				"Data penduduk tidak diaktifkan di server ini.",
			);
		}
		expect(asked).toEqual([]);
	});

	test("a second submit lands on the dashboard", async () => {
		await checkCode(secondTab, FIXTURE_CODE);
		await secondTab.getByRole("button", { name: "Lanjut" }).click();
		await secondTab.getByRole("button", { name: "Lanjut" }).click();
		await secondTab.getByRole("button", { name: "Siapkan desa" }).click();
		await expect(secondTab).toHaveURL(/\/admin$/);
		await expect(secondTab.getByText(ALREADY)).toHaveCount(0);
		await expect(secondTab.getByRole("alert")).toHaveCount(0);
	});
});
