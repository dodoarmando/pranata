import {
	type Browser,
	type BrowserContext,
	expect,
	type Page,
	test,
} from "@playwright/test";
import type { Permission } from "../src/api/generated/model";
import { getUpdateRoleUrl } from "../src/api/generated/roles/roles";
import { getDeactivateUserUrl } from "../src/api/generated/users/users";
import { analyzeAxe } from "./axe";
import {
	ADMINISTRATORS,
	ANONYMOUS,
	type Api,
	anOfficial,
	aRole,
	arrange,
	aUser,
	redeem,
	sessionApi,
	sessionFile,
	signIn,
	tag,
} from "./helpers/arrange";

const PASSWORD = "neng-password-123";
const NO_ACCESS = "Anda tidak memiliki hak akses untuk halaman ini.";
const ADMIN_NAME = "Admin Akses";

// Every test starts signed in as the access Administrator (auth.setup.ts) and
// makes the Roles and Users it looks at, so none depends on another.
test.use({
	viewport: { width: 390, height: 844 },
	storageState: sessionFile("access"),
});

// A browser of somebody else: it does not inherit the saved session.
async function newContext(browser: Browser): Promise<BrowserContext> {
	return browser.newContext({
		ignoreHTTPSErrors: true,
		viewport: { width: 390, height: 844 },
		storageState: ANONYMOUS,
	});
}

// Opens an Access Link, sets the password and signs in.
async function redeemAndSignIn(
	page: Page,
	link: string,
	username: string,
	password: string,
) {
	await page.goto(`/akses${new URL(link).hash}`);
	await page.getByLabel("Kata sandi baru").fill(password);
	await page.getByLabel("Ulangi kata sandi").fill(password);
	await page.getByRole("button", { name: "Simpan kata sandi" }).click();
	await expect(page).toHaveURL(/\/masuk$/);
	await page.getByLabel("Nama pengguna").fill(username);
	await page.getByLabel("Kata sandi", { exact: true }).fill(password);
	await page.getByRole("button", { name: "Masuk", exact: true }).click();
	await expect(page).toHaveURL(/\/admin$/);
}

// The access Administrator's API, with Sudo Mode open: creating or changing a
// Role or a User needs it, and no test counts on another one's window.
async function withSudo(api: Api): Promise<Api> {
	await api.sudo(ADMINISTRATORS.access.password);
	return api;
}

// A Role of its own and a User on it, both named after this test.
async function aMember(
	api: Api,
	name = "Neng Sari",
	permissions: Permission[] = ["content.write"],
) {
	const suffix = tag();
	const role = await aRole(api, `Kontributor Web ${suffix}`, permissions);
	const user = await aUser(api, {
		username: `neng-${suffix}`,
		displayName: `${name} ${suffix}`,
		roleId: role.id,
	});
	return { role, user };
}

// A User on the users screen. These tests run on a phone, where the table is a
// list.
function userRow(page: Page, name: string) {
	return page
		.locator("#konten")
		.getByRole("listitem")
		.filter({ hasText: name });
}

async function readLinkDialog(page: Page): Promise<string> {
	const dialog = page.getByRole("dialog");
	await expect(
		dialog.getByRole("heading", { name: /^Tautan akses untuk / }),
	).toBeVisible();
	return dialog.getByLabel("Tautan akses", { exact: true }).inputValue();
}

test.describe("users and access links", () => {
	test("administrator creates an editor role and a user, the user signs in", async ({
		page,
		browser,
	}) => {
		const suffix = tag();
		const roleName = `Kontributor Web ${suffix}`;
		const name = `Neng Sari ${suffix}`;
		const username = `neng-${suffix}`;
		await withSudo(await arrange(page.request));

		await page.goto("/admin/sistem/peran");
		await expect(
			page.getByRole("heading", { name: "Peran", level: 1 }),
		).toBeVisible();
		await page.getByRole("button", { name: "Tambah peran" }).click();
		await page.getByLabel("Nama peran").fill(roleName);
		await page.getByRole("checkbox", { name: /Menulis konten/ }).check();
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(
			page.getByRole("button", { name: new RegExp(roleName) }),
		).toContainText("0 pengguna, 1 hak akses");

		await page.goto("/admin/sistem/pengguna");
		await expect(
			page.getByRole("heading", { name: "Pengguna", level: 1 }),
		).toBeVisible();
		await page.getByRole("button", { name: "Tambah pengguna" }).click();
		await page.getByLabel("Nama lengkap").fill(name);
		await page.getByLabel("Nama pengguna").fill(username);
		await page.getByLabel("Peran", { exact: true }).click();
		await page.getByRole("option", { name: roleName }).click();
		await page.getByRole("button", { name: "Simpan", exact: true }).click();

		// Sudo Mode is open, so no password prompt here.
		const link = await readLinkDialog(page);
		expect(link).toContain("/akses#");
		await page.getByRole("button", { name: "Selesai" }).click();
		await expect(userRow(page, name)).toContainText(roleName);

		const context = await newContext(browser);
		const member = await context.newPage();
		await redeemAndSignIn(member, link, username, PASSWORD);
		await expect(member.getByText("Sistem", { exact: true })).toHaveCount(0);
		await member.goto("/admin/desa/profil");
		await expect(member.getByText(NO_ACCESS)).toBeVisible();
		await context.close();
	});

	test("an administrator links a user to an official", async ({ page }) => {
		const api = await withSudo(await arrange(page.request));
		const { user } = await aMember(api);
		// No Tenure: linking does not need one.
		const official = await anOfficial(api, `Siti Akses ${tag()}`);

		await page.goto("/admin/sistem/pengguna");
		const row = userRow(page, user.displayName);
		await expect(row).toContainText("Tidak terhubung");
		await page
			.getByRole("button", { name: `Menu untuk ${user.displayName}` })
			.click();
		await page.getByRole("menuitem", { name: "Ubah" }).click();
		await page.getByLabel("Perangkat desa (opsional)").click();
		await page.getByRole("option", { name: official.name }).click();
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(row).toContainText(official.name);
		await expect(row).not.toContainText("Tidak terhubung");
	});

	test("deactivation signs the user out", async ({ page, browser }) => {
		const api = await withSudo(await arrange(page.request));
		const { user } = await aMember(api);
		// The session this test ends is its own.
		const context = await newContext(browser);
		expect((await redeem(context.request, user.link, PASSWORD)).status()).toBe(
			204,
		);
		await signIn(context.request, user.username, PASSWORD);
		const member = await context.newPage();
		await member.goto("/admin");
		await expect(member).toHaveURL(/\/admin$/);
		await expect(
			member.getByRole("heading", { name: /^Selamat datang, / }),
		).toBeVisible();

		await page.goto("/admin/sistem/pengguna");
		await page
			.getByRole("button", { name: `Menu untuk ${user.displayName}` })
			.click();
		await page.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(
			page.getByText(
				`Nonaktifkan ${user.displayName}? Sesi masuknya berakhir dan tautan aksesnya tidak berlaku lagi.`,
			),
		).toBeVisible();
		await page
			.getByRole("dialog")
			.getByRole("button", { name: "Nonaktifkan" })
			.click();
		await expect(userRow(page, user.displayName)).toContainText("Nonaktif");

		await member.goto("/admin");
		await expect(member).toHaveURL(/\/masuk/);
		await context.close();
	});

	test("role in use cannot be deleted", async ({ page }) => {
		const api = await withSudo(await arrange(page.request));
		const { role } = await aMember(api);

		await page.goto("/admin/sistem/peran");
		await page.getByRole("button", { name: new RegExp(role.name) }).click();
		await page.getByRole("button", { name: "Hapus peran" }).click();
		await page
			.getByRole("dialog")
			.getByRole("button", { name: "Hapus", exact: true })
			.click();
		await expect(
			page.getByText("Peran masih dipakai pengguna, jadi tidak dapat dihapus."),
		).toBeVisible();
	});

	test("the roles screen has no axe violations", async ({ page }) => {
		const api = await withSudo(await arrange(page.request));
		const { role } = await aMember(api);

		await page.goto("/admin/sistem/peran");
		await page.getByRole("button", { name: new RegExp(role.name) }).click();
		await expect(page.getByLabel("Nama peran")).toHaveValue(role.name);
		const results = await analyzeAxe(page);
		expect(results.violations, "/admin/sistem/peran").toEqual([]);
	});

	test("the users screen and the access link dialog have no axe violations", async ({
		page,
	}) => {
		const api = await withSudo(await arrange(page.request));
		const { user } = await aMember(api);

		await page.goto("/admin/sistem/pengguna");
		await expect(userRow(page, user.displayName)).toBeVisible();
		const screen = await analyzeAxe(page);
		expect(screen.violations, "/admin/sistem/pengguna").toEqual([]);

		await page
			.getByRole("button", { name: `Menu untuk ${user.displayName}` })
			.click();
		await page.getByRole("menuitem", { name: "Buat tautan akses" }).click();
		await readLinkDialog(page);
		const dialog = await analyzeAxe(page);
		expect(dialog.violations, "access link dialog").toEqual([]);
	});

	test("the audit log shows the deactivation and has no axe violations", async ({
		page,
	}) => {
		const api = await withSudo(await arrange(page.request));
		const { user } = await aMember(api);
		await api.post(getDeactivateUserUrl(user.id));
		// An edit, so the audit log has an entry with before and after values.
		const edited = await aRole(api, `Pengelola Pengguna ${tag()}`, [
			"user.manage",
		]);
		await api.put(getUpdateRoleUrl(edited.id), {
			name: edited.name,
			permissions: ["user.manage", "audit.read"],
		});

		await page.goto("/admin/sistem/log-audit");
		await expect(
			page.getByRole("heading", { name: "Log audit", level: 1 }),
		).toBeVisible();
		const deactivated = page
			.getByRole("listitem")
			.filter({ hasText: `Pengguna ${user.username}` })
			.filter({ hasText: "Menonaktifkan" });
		await expect(deactivated).toHaveCount(1);
		// The API words its summaries in English; the screen does not show them.
		await expect(page.locator("#konten")).not.toContainText("Deactivated");

		const edit = page
			.getByRole("listitem")
			.filter({ hasText: `Peran ${edited.name}` })
			.filter({ hasText: "Mengubah" });
		await edit.locator("summary").click();
		for (const name of ["Kolom", "Sebelum", "Sesudah"])
			await expect(edit.getByRole("columnheader", { name })).toBeVisible();

		const results = await analyzeAxe(page);
		expect(results.violations, "/admin/sistem/log-audit").toEqual([]);
	});

	// A request the API would answer with Sudo Mode closed, once.
	async function requireSudoOnce(page: Page, url: string) {
		await page.route(
			url,
			(route) =>
				route.fulfill({
					status: 403,
					contentType: "application/problem+json",
					body: JSON.stringify({
						type: "about:blank",
						title: "Forbidden",
						status: 403,
						code: "sudo_required",
					}),
				}),
			{ times: 1 },
		);
	}

	const REGISTRATION_START = "**/api/auth/passkeys/registration/start";

	async function addVirtualAuthenticator(page: Page) {
		const cdp = await page.context().newCDPSession(page);
		await cdp.send("WebAuthn.enable");
		await cdp.send("WebAuthn.addVirtualAuthenticator", {
			options: {
				protocol: "ctap2",
				transport: "internal",
				hasResidentKey: true,
				hasUserVerification: true,
				isUserVerified: true,
				automaticPresenceSimulation: true,
			},
		});
	}

	// Registers a Passkey for the signed-in User, through the account screen.
	async function addPasskey(page: Page): Promise<void> {
		const name = `Kunci akses ${tag()}`;
		await withSudo(await arrange(page.request));
		await addVirtualAuthenticator(page);
		await page.goto("/admin/akun");
		await page.getByRole("button", { name: "Tambah passkey" }).click();
		await page.getByLabel("Nama passkey").fill(name);
		await page.getByRole("button", { name: "Lanjutkan" }).click();
		await expect(
			page.getByRole("listitem").filter({ hasText: name }),
		).toBeVisible();
	}

	test("cancelling sudo is quiet", async ({ page }) => {
		await page.goto("/admin/akun");
		await requireSudoOnce(page, REGISTRATION_START);
		await page.getByRole("button", { name: "Tambah passkey" }).click();
		await page.getByLabel("Nama passkey").fill("Kunci sementara");
		await page.getByRole("button", { name: "Lanjutkan" }).click();

		const sudo = page.getByRole("dialog");
		await expect(
			sudo.getByRole("heading", { name: "Konfirmasi kata sandi" }),
		).toBeVisible();
		await sudo.getByRole("button", { name: "Batal" }).click();

		// The dialog leaves after its closing animation, long after the
		// cancelled request settled: a toast or a new dialog would be up by then.
		await expect(page.getByRole("dialog")).toHaveCount(0);
		await page.waitForLoadState("networkidle");
		await expect(page.locator("[data-sonner-toast]")).toHaveCount(0);
		await expect(page.getByRole("dialog")).toHaveCount(0);
	});

	test("own row offers no passkey removal", async ({ page }) => {
		await addPasskey(page);

		await page.goto("/admin/sistem/pengguna");
		await page
			.getByRole("button", { name: `Menu untuk ${ADMIN_NAME}` })
			.click();
		await expect(page.getByRole("menuitem", { name: "Ubah" })).toBeVisible();
		await expect(
			page.getByRole("menuitem", { name: "Hapus semua passkey" }),
		).toHaveCount(0);
	});

	test("the sudo dialog has no axe violations on the passkey path", async ({
		page,
	}) => {
		// The dialog offers the passkey path only to a User who has one.
		await addPasskey(page);
		await requireSudoOnce(page, REGISTRATION_START);
		await page.getByRole("button", { name: "Tambah passkey" }).click();
		await page.getByLabel("Nama passkey").fill("Kunci kedua");
		await page.getByRole("button", { name: "Lanjutkan" }).click();

		const sudo = page.getByRole("dialog");
		await expect(
			sudo.getByRole("heading", { name: "Konfirmasi kata sandi" }),
		).toBeVisible();
		const usePasskey = sudo.getByRole("button", { name: "Gunakan passkey" });
		await expect(usePasskey).toBeVisible();
		// "Gunakan passkey" comes before the footer buttons.
		const names = await sudo.getByRole("button").allTextContents();
		expect(names.indexOf("Gunakan passkey")).toBeLessThan(
			names.indexOf("Batal"),
		);

		// Hold the passkey ceremony open so the dialog stays on that path.
		let release: () => void = () => {};
		const held = new Promise<void>((resolve) => {
			release = resolve;
		});
		await page.route("**/api/auth/sudo/passkey/start", async (route) => {
			await held;
			await route.abort();
		});
		await usePasskey.click();
		await expect(
			sudo.getByRole("heading", { name: "Konfirmasi dengan passkey" }),
		).toBeVisible();
		const results = await analyzeAxe(page);
		expect(results.violations, "sudo dialog, passkey path").toEqual([]);

		release();
		await sudo.getByRole("button", { name: "Batal" }).click();
		await expect(page.getByRole("dialog")).toBeHidden();
	});
});

test.describe("a user who is not an administrator", () => {
	test.use({ storageState: sessionFile("manager") });

	test("a user manager is not offered the Administrator role", async ({
		browser,
	}) => {
		// A User of its own with user.manage and no role.manage: the shared
		// manager holds both, and either one lets the Roles load.
		const admin = await withSudo(await sessionApi("access"));
		const { role: within, user } = await aMember(admin, "Pengelola", [
			"user.manage",
			"audit.read",
		]);
		const beyond = await aRole(admin, `Penulis ${tag()}`, ["content.write"]);
		await admin.context.dispose();

		const context = await newContext(browser);
		expect((await redeem(context.request, user.link, PASSWORD)).status()).toBe(
			204,
		);
		await signIn(context.request, user.username, PASSWORD);
		const page = await context.newPage();
		await page.goto("/admin/sistem/pengguna");
		await page.getByRole("button", { name: "Tambah pengguna" }).click();
		await page.getByLabel("Peran", { exact: true }).click();
		await expect(page.getByRole("option", { name: within.name })).toBeVisible();
		await expect(
			page.getByRole("option", { name: "Administrator" }),
		).toHaveCount(0);
		await expect(page.getByRole("option", { name: beyond.name })).toHaveCount(
			0,
		);
		await context.close();
	});

	test("users screen follows canManage", async ({ page }) => {
		await page.goto("/admin/sistem/pengguna");
		await expect(userRow(page, ADMIN_NAME)).toBeVisible();
		// An Administrator's row offers no menu at all.
		await expect(
			page.getByRole("button", { name: `Menu untuk ${ADMIN_NAME}` }),
		).toHaveCount(0);

		await page
			.getByRole("button", { name: "Menu untuk Pengelola Akses" })
			.click();
		await page.getByRole("menuitem", { name: "Ubah" }).click();
		await expect(page.getByLabel("Peran", { exact: true })).toBeDisabled();
	});

	test("roles screen for role.manage without administrator", async ({
		page,
	}) => {
		const admin = await withSudo(await sessionApi("access"));
		const role = await aRole(admin, `Peninjau Log ${tag()}`, ["audit.read"]);

		await page.goto("/admin/sistem/peran");
		await expect(
			page.getByRole("heading", { name: "Peran", level: 1 }),
		).toBeVisible();
		await page.getByRole("button", { name: new RegExp(role.name) }).click();
		await expect(page.getByLabel("Nama peran")).toHaveValue(role.name);
		await expect(
			page.getByRole("button", { name: "Simpan", exact: true }),
		).toBeEnabled();

		// The Role grows past this User after the screen loaded it.
		await admin.put(getUpdateRoleUrl(role.id), {
			name: role.name,
			permissions: ["audit.read", "content.write"],
		});
		await admin.context.dispose();
		await page.getByLabel("Nama peran").fill(`${role.name} Baru`);
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(
			page.getByText(
				"Peran ini memiliki hak akses yang tidak Anda miliki, jadi tidak dapat Anda ubah atau hapus.",
			),
		).toBeVisible();
	});

	test("audit log refuses a reversed range", async ({ page }) => {
		const ranged: string[] = [];
		page.on("request", (request) => {
			const url = request.url();
			if (url.includes("/api/admin/audit") && /from=.*to=|to=.*from=/.test(url))
				ranged.push(url);
		});
		await page.goto("/admin/sistem/log-audit");
		await expect(
			page.getByRole("heading", { name: "Log audit", level: 1 }),
		).toBeVisible();
		await page.getByLabel("Sampai").fill("2026-01-01");
		await page.getByLabel("Dari").fill("2026-02-01");
		await expect(
			page.getByText("Tanggal selesai harus sesudah tanggal mulai."),
		).toBeVisible();
		await expect(page.getByRole("dialog")).toHaveCount(0);
		await expect(page.locator("[data-sonner-toast]")).toHaveCount(0);

		// A valid range does ask, and a request for the reversed one would have
		// gone out before it.
		const answered = page.waitForResponse((res) =>
			res.url().includes("from=2025-12-01"),
		);
		await page.getByLabel("Dari").fill("2025-12-01");
		await answered;
		await expect(
			page.getByText("Tanggal selesai harus sesudah tanggal mulai."),
		).toBeHidden();
		expect(ranged.filter((url) => !url.includes("from=2025-12-01"))).toEqual(
			[],
		);
	});
});
