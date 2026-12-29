import { spawnSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
	type APIRequestContext,
	expect,
	type Page,
	request,
	test,
} from "@playwright/test";
import {
	apbdes,
	DEMO_FAMILIES,
	HERO,
	QUICK_LINKS,
	REGION,
	VILLAGE_HEADS,
} from "../seed/demo/content";
import { demoFamilies } from "../seed/residents";
import { getListAuditEntriesUrl } from "../src/api/generated/audit/audit";
import {
	getConfirmSudoUrl,
	getGetMeUrl,
	getLoginUrl,
	getSetPasswordWithAccessLinkUrl,
} from "../src/api/generated/auth/auth";
import type {
	AuditPage,
	AuditRow,
	ChangePage,
	CreatedUser,
	MonthDetail,
	PopulationStatus,
	RoleDetail,
	SessionInfo,
} from "../src/api/generated/model";
import {
	getGetMonthUrl,
	getGetPopulationStatusUrl,
	getListChangesUrl,
} from "../src/api/generated/population/population";
import { getListRolesUrl } from "../src/api/generated/roles/roles";
import { getCreateUserUrl } from "../src/api/generated/users/users";
import {
	NOINIT_ORIGIN,
	SETUP_ADMIN_PASSWORD,
	SETUP_ADMIN_USERNAME,
} from "./stack";

// The --no-init pod after `just seed-check` ran the demo seed on it (D-56).
// The `demo-seed` project runs this file only; the public pages are checked
// at 390x844 like every public spec (D-06).
test.use({ baseURL: NOINIT_ORIGIN, viewport: { width: 390, height: 844 } });
test.describe.configure({ mode: "serial" });

const here = dirname(fileURLToPath(import.meta.url));
const DEMO_SEED = resolve(here, "../seed/demo/run.ts");

const newestApbdes = Math.max(...apbdes(new Date()).map((year) => year.year));

// D-58: the hero, then the sections below it, in this order. "Data penduduk"
// is there because the seed locks its residents (D-89).
const SECTION_HEADINGS = [
	"Kantor desa",
	"Pengumuman",
	"Akses cepat",
	"Berita terbaru",
	"Agenda mendatang",
	"Galeri",
	`APBDes ${newestApbdes}`,
	"Wilayah desa",
	"Data penduduk",
	"Sambutan Kepala Desa",
	"Dokumen terbaru",
	"Kontak penting",
	"Mitra desa",
];

function section(page: Page, heading: string) {
	return page.locator("main section", {
		has: page.getByRole("heading", { level: 2, name: heading }),
	});
}

test("demo seed fills every home section", async ({ page }) => {
	await page.goto("/");
	await expect(page.locator("main :is(h1, section h2)")).toHaveText([
		HERO.heading,
		...SECTION_HEADINGS,
	]);
	// 1. The hero, with its search box and the Quick Links.
	const hero = page.locator("main section.home-hero");
	await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
	await expect(
		hero.getByRole("searchbox", { name: "Cari informasi desa" }),
	).toBeVisible();
	await expect(hero.getByRole("button", { name: "Cari" })).toBeVisible();
	const links = hero.locator(".home-chips a");
	await expect(links).toHaveText(QUICK_LINKS.map((link) => link.label));
	for (const [index, link] of QUICK_LINKS.entries()) {
		await expect(links.nth(index)).toHaveAttribute("href", link.target);
	}
	for (const heading of SECTION_HEADINGS) {
		await expect(section(page, heading), heading).toBeVisible();
	}
	// The residents are invented, and the section says so (D-65).
	await expect(section(page, "Data penduduk")).toContainText("Data contoh");
});

test("the population page lists the Hamlets, which add up", async ({
	page,
}) => {
	await page.goto("/penduduk");
	const rows = page.locator(".site-figure-table tbody tr");
	await expect(rows.locator("th")).toHaveText(
		REGION.map((hamlet) => hamlet.name),
	);
	// The demo village is large enough that no figure here is in words.
	const number = (text: string) => {
		expect(text).toMatch(/^\d{1,3}(\.\d{3})*$/);
		return Number(text.replaceAll(".", ""));
	};
	const people = await rows.locator("td:nth-of-type(1)").allTextContents();
	const total = await page.locator(".site-totals dd").first().textContent();
	expect(people.reduce((sum, one) => sum + number(one), 0)).toBe(
		number(total ?? ""),
	);
});

test("past village heads are listed", async ({ page }) => {
	await page.goto("/pemerintahan");
	const past = section(page, "Kepala desa dari masa ke masa").locator("li");
	const ended = VILLAGE_HEADS.filter((head) => head.endsOn !== null);
	await expect(past).toHaveCount(ended.length);
	for (const head of ended) {
		const name = head.kind === "appointee" ? `Pj. ${head.name}` : head.name;
		await expect(past.filter({ hasText: name })).toHaveCount(1);
	}
});

test("apbdes shows the amended version", async ({ page }) => {
	await page.goto("/apbdes");
	await expect(
		page.getByRole("heading", {
			level: 1,
			name: `APBDes Tahun ${newestApbdes}`,
		}),
	).toBeVisible();
	await expect(page.getByText(/^Versi Perubahan, ditetapkan /)).toBeVisible();
	await expect(
		page.getByRole("heading", { level: 2, name: "Realisasi Semester II" }),
	).toBeVisible();
});

// The demo seed adds invented residents where the Installation may hold them,
// as this pod may (`just seed-check`), locks them and records a first month
// (D-90). Who lives where does not change how many there are.
test("the demo residents are locked, and their first month has every kind of change", async ({
	page,
}) => {
	const before = demoFamilies(["rt"], DEMO_FAMILIES).flatMap(
		(family) => family.members,
	).length;
	// Three came, one was born, one died and two left; one came by mistake.
	const people = before + 1;
	// One came, one split off, and nobody is left in another.
	const families = DEMO_FAMILIES + 1;

	// The admin's tables, not the cards of a phone.
	await page.setViewportSize({ width: 1280, height: 800 });
	await page.goto("/masuk");
	await page.getByLabel("Nama pengguna").fill(SETUP_ADMIN_USERNAME);
	await page
		.getByLabel("Kata sandi", { exact: true })
		.fill(SETUP_ADMIN_PASSWORD);
	await page.getByRole("button", { name: "Masuk", exact: true }).click();
	await expect(page).toHaveURL(/\/admin$/);

	// Locked, with this month as the first.
	const get = async <T>(path: string): Promise<T> => {
		const answer = await page.request.get(path);
		expect(answer.ok(), path).toBe(true);
		return (await answer.json()) as T;
	};
	const status = await get<PopulationStatus>(getGetPopulationStatusUrl());
	expect(status.locked).toBe(true);
	// The one the seed locked in, whatever month it is here by now.
	expect(status.first_month).toMatch(/^\d{4}-\d{2}-01$/);
	const month = status.first_month as string;

	// The open month adds up.
	const name = new Date(month).toLocaleDateString("id-ID", {
		month: "long",
		year: "numeric",
		timeZone: "UTC",
	});
	await page.goto("/admin/kependudukan/rekap");
	await expect(page.getByRole("heading", { level: 1 })).toContainText(
		"Data contoh",
	);
	const row = page.getByRole("row").filter({ hasText: name });
	await expect(row).toContainText(`${people} orang, ${families} KK`);
	await row.getByRole("link", { name }).click();
	await expect(
		page.getByRole("table", { name: `Jumlah penduduk ${name}` }),
	).toBeVisible();
	await expect(page.getByRole("main").getByRole("alert")).toHaveCount(0);
	const { difference } = await get<MonthDetail>(
		getGetMonthUrl(month.slice(0, 7)),
	);
	expect(difference).toBeNull();

	// Each kind of change, and one that was voided.
	await page.goto("/admin/kependudukan/peristiwa");
	const kinds = [
		"Kelahiran",
		"Kematian",
		"Kedatangan",
		"Kedatangan",
		"Kepindahan",
		"Pindah RT",
		"Pindah keluarga",
		"Pindah keluarga",
	];
	const changes = page.getByRole("row").filter({ has: page.getByRole("link") });
	await expect(changes).toHaveCount(kinds.length);
	for (const kind of new Set(kinds)) {
		await expect(
			changes.filter({ has: page.getByRole("cell", { name: kind }) }),
			kind,
		).toHaveCount(kinds.filter((one) => one === kind).length);
	}
	const voided = changes.filter({ hasText: "Dibatalkan" });
	await expect(voided).toHaveCount(1);
	await expect(voided).toContainText("Kedatangan");

	// A split makes its mover a head, and a join does not.
	const { changes: listed } = (await (
		await page.request.post(getListChangesUrl(), {
			headers: {
				"x-csrf-token": (await get<SessionInfo>(getGetMeUrl())).csrf_token,
			},
			data: { filter: { kind: "regroup" } },
		})
	).json()) as ChangePage;
	const [join, split] = listed;
	for (const [change, became] of [
		[split, "Anak, menjadi Kepala Keluarga"],
		[join, "Anak, menjadi Famili Lain"],
	] as const) {
		await page.goto(`/admin/kependudukan/peristiwa/${change?.id}`);
		await expect(
			page.getByRole("region", { name: "Orang" }).getByText(became),
		).toBeVisible();
	}
	expect(split?.families.some(({ created }) => created)).toBe(true);
	expect(join?.families.some(({ created }) => created)).toBe(false);

	// One who left again and one who is still here.
	await page.goto("/admin/kependudukan/sementara");
	const stays = page.getByRole("row").filter({ has: page.getByRole("link") });
	await expect(stays).toHaveCount(2);
	await expect(stays.filter({ hasText: "Masih di sini" })).toHaveCount(1);
});

async function auditLog(api: APIRequestContext): Promise<AuditRow[]> {
	const rows: AuditRow[] = [];
	let before: string | undefined;
	do {
		const res = await api.get(getListAuditEntriesUrl({ limit: "200", before }));
		expect(res.ok()).toBeTruthy();
		const page = (await res.json()) as AuditPage;
		rows.push(...page.entries);
		before = page.next ?? undefined;
	} while (before);
	return rows;
}

// A second Administrator with a fresh, unused Access Link: the worst case, an
// operator who runs the seed with a valid link against a filled Installation.
// The username is unique per attempt: a CI retry runs on the same pod, where
// the first attempt's User already exists.
const LINKED_PASSWORD = "tautan-password-123";

const isUserUpdate = (row: AuditRow) =>
	row.action === "update" && row.object_type === "user";

test("demo seed refuses an Installation with a Village", async () => {
	const linkedUsername = `tautan-${Date.now().toString(36)}`;
	const api = await request.newContext({
		baseURL: NOINIT_ORIGIN,
		ignoreHTTPSErrors: true,
	});
	const login = await api.post(getLoginUrl(), {
		data: { username: SETUP_ADMIN_USERNAME, password: SETUP_ADMIN_PASSWORD },
	});
	expect(login.ok()).toBeTruthy();
	const { csrf_token: csrf } = (await login.json()) as { csrf_token: string };
	const headers = { "x-csrf-token": csrf };
	const sudo = await api.post(getConfirmSudoUrl(), {
		headers,
		data: { password: SETUP_ADMIN_PASSWORD },
	});
	expect(sudo.ok()).toBeTruthy();
	const roles = (await (
		await api.get(getListRolesUrl())
	).json()) as RoleDetail[];
	const administrator = roles.find((role) => role.is_administrator);
	expect(administrator).toBeDefined();
	const created = await api.post(getCreateUserUrl(), {
		headers,
		data: {
			display_name: "Admin Tautan",
			username: linkedUsername,
			role_id: administrator?.id,
		},
	});
	expect(created.ok()).toBeTruthy();
	const { access_link: link } = (await created.json()) as CreatedUser;

	const before = await auditLog(api);
	const run = spawnSync("bun", [DEMO_SEED, "--origin", NOINIT_ORIGIN], {
		env: {
			...process.env,
			PRANATA_SEED_USERNAME: linkedUsername,
			PRANATA_SEED_PASSWORD: LINKED_PASSWORD,
			PRANATA_SEED_ACCESS_LINK: link.url,
			PRANATA_SEED_INSECURE_TLS: "1",
		},
		encoding: "utf8",
	});
	expect(run.status, run.stderr).toBe(3);
	expect(run.stderr).toContain(
		`seed: ${NOINIT_ORIGIN} already has a Village; the demo seed only fills an empty Installation`,
	);

	// It wrote nothing: the Audit Log total is the same (it did not even sign
	// in), and redeeming the link left no `update user` entry.
	const after = await auditLog(api);
	expect(after.length).toBe(before.length);
	const known = new Set(before.map((row) => row.id));
	expect(after.filter((row) => !known.has(row.id))).toEqual([]);
	expect(after.filter(isUserUpdate).length).toBe(
		before.filter(isUserUpdate).length,
	);

	// And the link is still unused: it redeems now.
	const redeem = await api.post(getSetPasswordWithAccessLinkUrl(), {
		data: {
			token: new URL(link.url).hash.slice(1),
			password: LINKED_PASSWORD,
		},
	});
	expect(redeem.status()).toBe(204);
	await api.dispose();
});
