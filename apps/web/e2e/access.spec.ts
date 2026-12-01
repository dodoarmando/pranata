import {
	type APIRequestContext,
	type Browser,
	type BrowserContext,
	expect,
	type Page,
	request,
	test,
} from "@playwright/test";
import { analyzeAxe } from "./axe";
import {
	ORIGIN,
	USERS_ADMIN_PASSWORD,
	USERS_ADMIN_USERNAME,
	usersAdminAccessLink,
} from "./stack";

const PASSWORD = "neng-password-123";
const NO_ACCESS = "Anda tidak memiliki hak akses untuk halaman ini.";

test.use({ viewport: { width: 390, height: 844 } });
test.describe.configure({ mode: "serial" });

async function newContext(browser: Browser): Promise<BrowserContext> {
	return browser.newContext({
		ignoreHTTPSErrors: true,
		viewport: { width: 390, height: 844 },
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

// The Administrator's own API session, used only to prepare data the screens
// under test need.
async function adminApi(): Promise<{
	api: APIRequestContext;
	post: (path: string, data: unknown) => Promise<unknown>;
	put: (path: string, data: unknown) => Promise<unknown>;
}> {
	const api = await request.newContext({
		baseURL: ORIGIN,
		ignoreHTTPSErrors: true,
	});
	const login = await api.post("/api/auth/login", {
		data: { username: USERS_ADMIN_USERNAME, password: USERS_ADMIN_PASSWORD },
	});
	expect(login.ok()).toBeTruthy();
	const { csrf_token: csrf } = (await login.json()) as { csrf_token: string };
	const headers = { "x-csrf-token": csrf };
	const sudo = await api.post("/api/auth/sudo", {
		headers,
		data: { password: USERS_ADMIN_PASSWORD },
	});
	expect(sudo.ok()).toBeTruthy();
	return {
		api,
		post: async (path, data) => {
			const response = await api.post(path, { headers, data });
			expect(response.ok(), path).toBeTruthy();
			return response.json();
		},
		put: async (path, data) => {
			const response = await api.put(path, { headers, data });
			expect(response.ok(), path).toBeTruthy();
			return response.json();
		},
	};
}

async function readLinkDialog(page: Page): Promise<string> {
	const dialog = page.getByRole("dialog");
	await expect(
		dialog.getByRole("heading", { name: /^Tautan akses untuk / }),
	).toBeVisible();
	return dialog.getByLabel("Tautan akses", { exact: true }).inputValue();
}

test.describe("users and access links", () => {
	let admin: BrowserContext;
	let adminPage: Page;
	let nengContext: BrowserContext;
	let nengPage: Page;

	test.beforeAll(async ({ browser }) => {
		admin = await newContext(browser);
		adminPage = await admin.newPage();
		await redeemAndSignIn(
			adminPage,
			usersAdminAccessLink(),
			USERS_ADMIN_USERNAME,
			USERS_ADMIN_PASSWORD,
		);
	});

	test.afterAll(async () => {
		await admin.close();
		await nengContext?.close();
	});

	test("administrator creates an editor role and a user, the user signs in", async ({
		browser,
	}) => {
		await adminPage.goto("/admin/sistem/peran");
		await expect(
			adminPage.getByRole("heading", { name: "Peran", level: 2 }),
		).toBeVisible();
		await adminPage.getByRole("button", { name: "Tambah peran" }).click();
		await adminPage.getByLabel("Nama peran").fill("Kontributor Web");
		await adminPage.getByRole("checkbox", { name: /Menulis konten/ }).check();
		await adminPage
			.getByRole("button", { name: "Simpan", exact: true })
			.click();
		await expect(
			adminPage.getByRole("button", { name: /Kontributor Web/ }),
		).toContainText("0 pengguna · 1 hak akses");

		await adminPage.goto("/admin/sistem/pengguna");
		await expect(
			adminPage.getByRole("heading", { name: "Pengguna", level: 2 }),
		).toBeVisible();
		await adminPage.getByRole("button", { name: "Tambah pengguna" }).click();
		await adminPage.getByLabel("Nama lengkap").fill("Neng Sari");
		await adminPage.getByLabel("Nama pengguna").fill("neng");
		await adminPage.getByLabel("Peran", { exact: true }).click();
		await adminPage.getByRole("option", { name: "Kontributor Web" }).click();
		await adminPage
			.getByRole("button", { name: "Simpan", exact: true })
			.click();

		// Signing in opened the Sudo Mode window, so no password prompt here.
		const link = await readLinkDialog(adminPage);
		expect(link).toContain("/akses#");
		await adminPage.getByRole("button", { name: "Selesai" }).click();
		await expect(
			adminPage.getByRole("row", { name: /Neng Sari/ }),
		).toContainText("Kontributor Web");

		nengContext = await newContext(browser);
		nengPage = await nengContext.newPage();
		await redeemAndSignIn(nengPage, link, "neng", PASSWORD);
		await expect(nengPage.getByText("Sistem", { exact: true })).toHaveCount(0);
		await nengPage.goto("/admin/desa/profil");
		await expect(nengPage.getByText(NO_ACCESS)).toBeVisible();
	});

	test("an administrator links a user to an official", async () => {
		// The Administrator's browser session prepares an Official; no further
		// sign-in is needed. Sudo Mode is not needed for this route.
		const me = (await (await adminPage.request.get("/api/auth/me")).json()) as {
			csrf_token: string;
		};
		const headers = { "x-csrf-token": me.csrf_token };
		const create = async (path: string, data: unknown) => {
			const response = await adminPage.request.post(path, { headers, data });
			expect(response.ok(), path).toBeTruthy();
			return (await response.json()) as { id: string };
		};
		// No Tenure: the village spec counts the active and ended Tenures of
		// the shared Installation, so this one must not add any.
		await create("/api/admin/officials", { name: "Siti Akses" });

		await adminPage.goto("/admin/sistem/pengguna");
		const row = adminPage.getByRole("row", { name: /Neng Sari/ });
		await expect(row).toContainText("Tidak terhubung");
		await adminPage
			.getByRole("button", { name: "Menu untuk Neng Sari" })
			.click();
		await adminPage.getByRole("menuitem", { name: "Ubah" }).click();
		await adminPage.getByLabel("Perangkat desa (opsional)").click();
		await adminPage.getByRole("option", { name: "Siti Akses" }).click();
		await adminPage
			.getByRole("button", { name: "Simpan", exact: true })
			.click();
		await expect(row).toContainText("Siti Akses");
		await expect(row).not.toContainText("Tidak terhubung");
	});

	test("deactivation signs the user out", async () => {
		await adminPage.goto("/admin/sistem/pengguna");
		await adminPage
			.getByRole("button", { name: "Menu untuk Neng Sari" })
			.click();
		await adminPage.getByRole("menuitem", { name: "Nonaktifkan" }).click();
		await expect(
			adminPage.getByText(
				"Nonaktifkan Neng Sari? Sesi masuknya berakhir dan tautan aksesnya tidak berlaku lagi.",
			),
		).toBeVisible();
		await adminPage
			.getByRole("dialog")
			.getByRole("button", { name: "Nonaktifkan" })
			.click();
		await expect(
			adminPage.getByRole("row", { name: /Neng Sari/ }),
		).toContainText("Nonaktif");

		await nengPage.goto("/admin");
		await expect(nengPage).toHaveURL(/\/masuk/);
	});

	test("role in use cannot be deleted", async () => {
		await adminPage.goto("/admin/sistem/peran");
		await adminPage.getByRole("button", { name: /Kontributor Web/ }).click();
		await adminPage.getByRole("button", { name: "Hapus", exact: true }).click();
		await adminPage
			.getByRole("dialog")
			.getByRole("button", { name: "Hapus", exact: true })
			.click();
		await expect(
			adminPage.getByText(
				"Peran masih dipakai pengguna, jadi tidak dapat dihapus.",
			),
		).toBeVisible();
	});

	test("a user manager is not offered the Administrator role", async ({
		browser,
	}) => {
		const { api, post, put } = await adminApi();
		await post("/api/admin/roles", {
			name: "Pengelola Pengguna",
			permissions: ["user.manage"],
		});
		const roles = (await (await api.get("/api/admin/roles")).json()) as {
			id: string;
			name: string;
		}[];
		const role = roles.find((r) => r.name === "Pengelola Pengguna");
		// An edit, so the audit log has an entry with before and after values.
		await put(`/api/admin/roles/${role?.id}`, {
			name: "Pengelola Pengguna",
			permissions: ["user.manage", "audit.read"],
		});
		const created = (await post("/api/admin/users", {
			display_name: "Pengelola",
			username: "pengelola",
			role_id: role?.id,
		})) as { access_link: { url: string } };
		await api.dispose();

		const context = await newContext(browser);
		const page = await context.newPage();
		await redeemAndSignIn(page, created.access_link.url, "pengelola", PASSWORD);
		await page.goto("/admin/sistem/pengguna");
		await page.getByRole("button", { name: "Tambah pengguna" }).click();
		await page.getByLabel("Peran", { exact: true }).click();
		await expect(
			page.getByRole("option", { name: "Pengelola Pengguna" }),
		).toBeVisible();
		await expect(
			page.getByRole("option", { name: "Administrator" }),
		).toHaveCount(0);
		await expect(
			page.getByRole("option", { name: "Kontributor Web" }),
		).toHaveCount(0);
		await context.close();
	});

	test("the roles screen has no axe violations", async () => {
		await adminPage.goto("/admin/sistem/peran");
		await adminPage.getByRole("button", { name: /Kontributor Web/ }).click();
		await expect(adminPage.getByLabel("Nama peran")).toHaveValue(
			"Kontributor Web",
		);
		const results = await analyzeAxe(adminPage);
		expect(results.violations, "/admin/sistem/peran").toEqual([]);
	});

	test("the users screen and the access link dialog have no axe violations", async () => {
		await adminPage.goto("/admin/sistem/pengguna");
		await expect(
			adminPage.getByRole("row", { name: /Pengelola/ }),
		).toBeVisible();
		const screen = await analyzeAxe(adminPage);
		expect(screen.violations, "/admin/sistem/pengguna").toEqual([]);

		await adminPage
			.getByRole("button", { name: "Menu untuk Pengelola" })
			.click();
		await adminPage
			.getByRole("menuitem", { name: "Buat tautan akses" })
			.click();
		await readLinkDialog(adminPage);
		const dialog = await analyzeAxe(adminPage);
		expect(dialog.violations, "access link dialog").toEqual([]);
	});

	test("the audit log shows the deactivation and has no axe violations", async () => {
		await adminPage.goto("/admin/sistem/log-audit");
		await expect(
			adminPage.getByRole("heading", { name: "Log audit", level: 2 }),
		).toBeVisible();
		const entry = adminPage
			.getByRole("listitem")
			.filter({ hasText: "Deactivated user neng" });
		await expect(entry).toContainText("Menonaktifkan");
		await expect(entry).toContainText("Pengguna · Deactivated user neng");

		const edit = adminPage
			.getByRole("listitem")
			.filter({ hasText: "Edited role Pengelola Pengguna" });
		await edit.locator("summary").click();
		await expect(
			edit.getByRole("columnheader", { name: "Kolom" }),
		).toBeVisible();
		await expect(
			edit.getByRole("columnheader", { name: "Sebelum" }),
		).toBeVisible();
		await expect(
			edit.getByRole("columnheader", { name: "Sesudah" }),
		).toBeVisible();

		const results = await analyzeAxe(adminPage);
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

	test("cancelling sudo is quiet", async () => {
		await adminPage.goto("/admin/akun");
		await requireSudoOnce(adminPage, REGISTRATION_START);
		await adminPage.getByRole("button", { name: "Tambah passkey" }).click();
		await adminPage.getByLabel("Nama passkey").fill("Kunci sementara");
		await adminPage.getByRole("button", { name: "Lanjutkan" }).click();

		const sudo = adminPage.getByRole("dialog");
		await expect(
			sudo.getByRole("heading", { name: "Konfirmasi kata sandi" }),
		).toBeVisible();
		await sudo.getByRole("button", { name: "Batal" }).click();

		await expect(adminPage.getByRole("dialog")).toBeHidden();
		// Let a toast or a reopened dialog show up if either were coming.
		await adminPage.waitForTimeout(500);
		await expect(adminPage.locator("[data-sonner-toast]")).toHaveCount(0);
		await expect(adminPage.getByRole("dialog")).toBeHidden();
	});

	test("own row offers no passkey removal", async () => {
		const cdp = await admin.newCDPSession(adminPage);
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
		await adminPage.goto("/admin/akun");
		await adminPage.getByRole("button", { name: "Tambah passkey" }).click();
		await adminPage.getByLabel("Nama passkey").fill("Kunci akses");
		await adminPage.getByRole("button", { name: "Lanjutkan" }).click();
		await expect(
			adminPage.getByRole("listitem").filter({ hasText: "Kunci akses" }),
		).toBeVisible();

		await adminPage.goto("/admin/sistem/pengguna");
		await adminPage
			.getByRole("button", { name: "Menu untuk Admin Akses" })
			.click();
		await expect(
			adminPage.getByRole("menuitem", { name: "Ubah" }),
		).toBeVisible();
		await expect(
			adminPage.getByRole("menuitem", { name: "Hapus semua passkey" }),
		).toHaveCount(0);
	});

	test("the sudo dialog has no axe violations on the passkey path", async () => {
		await adminPage.goto("/admin/akun");
		await requireSudoOnce(adminPage, REGISTRATION_START);
		await adminPage.getByRole("button", { name: "Tambah passkey" }).click();
		await adminPage.getByLabel("Nama passkey").fill("Kunci kedua");
		await adminPage.getByRole("button", { name: "Lanjutkan" }).click();

		const sudo = adminPage.getByRole("dialog");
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
		await adminPage.route("**/api/auth/sudo/passkey/start", async (route) => {
			await held;
			await route.abort();
		});
		await usePasskey.click();
		await expect(
			sudo.getByRole("heading", { name: "Konfirmasi dengan passkey" }),
		).toBeVisible();
		const results = await analyzeAxe(adminPage);
		expect(results.violations, "sudo dialog, passkey path").toEqual([]);

		release();
		await sudo.getByRole("button", { name: "Batal" }).click();
		await expect(adminPage.getByRole("dialog")).toBeHidden();
		await adminPage.unroute("**/api/auth/sudo/passkey/start");
	});
});

test.describe("a user who is not an administrator", () => {
	let context: BrowserContext;
	let page: Page;
	let editableRoleId = "";

	test.beforeAll(async ({ browser }) => {
		const prepared = await adminApi();
		await prepared.post("/api/admin/roles", {
			name: "Pengelola Akses",
			permissions: ["user.manage", "role.manage", "audit.read"],
		});
		await prepared.post("/api/admin/roles", {
			name: "Peninjau Log",
			permissions: ["audit.read"],
		});
		const roles = (await (
			await prepared.api.get("/api/admin/roles")
		).json()) as {
			id: string;
			name: string;
		}[];
		const byName = (name: string) => roles.find((r) => r.name === name)?.id;
		editableRoleId = byName("Peninjau Log") ?? "";
		const created = (await prepared.post("/api/admin/users", {
			display_name: "Pengelola Akses",
			username: "pengakses",
			role_id: byName("Pengelola Akses"),
		})) as { access_link: { url: string } };
		await prepared.api.dispose();

		context = await newContext(browser);
		page = await context.newPage();
		await redeemAndSignIn(page, created.access_link.url, "pengakses", PASSWORD);
	});

	test.afterAll(async () => {
		await context?.close();
	});

	test("users screen follows canManage", async () => {
		await page.goto("/admin/sistem/pengguna");
		await expect(page.getByRole("row", { name: /Admin Akses/ })).toBeVisible();
		// An Administrator's row offers no menu at all.
		await expect(
			page.getByRole("button", { name: "Menu untuk Admin Akses" }),
		).toHaveCount(0);

		await page
			.getByRole("button", { name: "Menu untuk Pengelola Akses" })
			.click();
		await page.getByRole("menuitem", { name: "Ubah" }).click();
		await expect(page.getByLabel("Peran", { exact: true })).toBeDisabled();
	});

	test("roles screen for role.manage without administrator", async () => {
		await page.goto("/admin/sistem/peran");
		await expect(
			page.getByRole("heading", { name: "Peran", level: 2 }),
		).toBeVisible();
		await page.getByRole("button", { name: /Peninjau Log/ }).click();
		await expect(page.getByLabel("Nama peran")).toHaveValue("Peninjau Log");
		await expect(
			page.getByRole("button", { name: "Simpan", exact: true }),
		).toBeEnabled();

		// The Role grows past this User after the screen loaded it.
		const admin = await adminApi();
		await admin.put(`/api/admin/roles/${editableRoleId}`, {
			name: "Peninjau Log",
			permissions: ["audit.read", "content.write"],
		});
		await admin.api.dispose();
		await page.getByLabel("Nama peran").fill("Peninjau Log Baru");
		await page.getByRole("button", { name: "Simpan", exact: true }).click();
		await expect(
			page.getByText(
				"Peran ini memiliki hak akses yang tidak Anda miliki, jadi tidak dapat Anda ubah atau hapus.",
			),
		).toBeVisible();
	});

	test("audit log refuses a reversed range", async () => {
		const ranged: string[] = [];
		page.on("request", (request) => {
			const url = request.url();
			if (url.includes("/api/admin/audit") && /from=.*to=|to=.*from=/.test(url))
				ranged.push(url);
		});
		await page.goto("/admin/sistem/log-audit");
		await expect(
			page.getByRole("heading", { name: "Log audit", level: 2 }),
		).toBeVisible();
		await page.getByLabel("Sampai").fill("2026-01-01");
		await page.getByLabel("Dari").fill("2026-02-01");
		await expect(page.getByText("Rentang tanggal tidak valid.")).toBeVisible();
		await page.waitForTimeout(500);
		expect(ranged).toEqual([]);

		await page.getByLabel("Dari").fill("2025-12-01");
		await expect(page.getByText("Rentang tanggal tidak valid.")).toBeHidden();
	});
});
