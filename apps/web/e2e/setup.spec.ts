import {
	type Browser,
	type BrowserContext,
	expect,
	type Page,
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

// Walks a fresh wizard to step 3 ("Selesai").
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
	await expect(page.getByRole("heading", { name: "Selesai" })).toBeVisible();
}

// The pointer rests on the button that was just pressed, and the shared
// button's hover colour (primary at 80%) is below AA; the screens are checked
// at rest, so move the pointer away first.
async function axeAtRest(page: Page, label: string) {
	await page.mouse.move(0, 0);
	expect((await analyzeAxe(page)).violations, label).toEqual([]);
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

	test.afterAll(async () => {
		await context.close();
		stackScript("down", true);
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

	test("every wizard step has no axe violations", async () => {
		await page.goto("/admin/siapkan");
		await axeAtRest(page, "step 1");
		await checkCode(page, FIXTURE_CODE);
		await expect(
			page.getByText(`Desa ${VILLAGE_HEADING.slice(5)}`),
		).toBeVisible();
		await axeAtRest(page, "step 1 card");
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(page.getByLabel("Sebutan wilayah di bawah desa")).toHaveValue(
			"Dusun",
		);
		await axeAtRest(page, "step 2");
		await page.getByRole("button", { name: "Lanjut" }).click();
		await expect(page.getByRole("heading", { name: "Selesai" })).toBeVisible();
		await axeAtRest(page, "step 3");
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
