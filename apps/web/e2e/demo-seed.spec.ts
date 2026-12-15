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
import { APBDES, HERO, VILLAGE_HEADS } from "../seed/demo/content";
import { getListAuditEntriesUrl } from "../src/api/generated/audit/audit";
import { getLoginUrl } from "../src/api/generated/auth/auth";
import type { AuditPage, AuditRow } from "../src/api/generated/model";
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

const newestApbdes = Math.max(...APBDES.map((year) => year.year));

// D-58: the hero, then the eleven sections below it, in this order.
const SECTION_HEADINGS = [
	"Pengumuman",
	"Akses cepat",
	"Berita terbaru",
	"Agenda mendatang",
	"Galeri",
	`APBDes ${newestApbdes}`,
	"Wilayah desa",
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
	await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
	for (const heading of SECTION_HEADINGS) {
		await expect(section(page, heading), heading).toBeVisible();
	}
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
});

// Signing in and out are the session's own entries: the seed has to sign in to
// ask whether a Village exists, so they are the only ones a refused run adds.
const SESSION_ACTIONS = new Set(["sign_in", "sign_out"]);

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

test("demo seed refuses an Installation with a Village", async () => {
	const api = await request.newContext({
		baseURL: NOINIT_ORIGIN,
		ignoreHTTPSErrors: true,
	});
	const login = await api.post(getLoginUrl(), {
		data: { username: SETUP_ADMIN_USERNAME, password: SETUP_ADMIN_PASSWORD },
	});
	expect(login.ok()).toBeTruthy();
	const before = await auditLog(api);

	const env: NodeJS.ProcessEnv = {
		...process.env,
		PRANATA_SEED_USERNAME: SETUP_ADMIN_USERNAME,
		PRANATA_SEED_PASSWORD: SETUP_ADMIN_PASSWORD,
		PRANATA_SEED_INSECURE_TLS: "1",
	};
	delete env.PRANATA_SEED_ACCESS_LINK;
	const run = spawnSync("bun", [DEMO_SEED, "--origin", NOINIT_ORIGIN], {
		env,
		encoding: "utf8",
	});
	expect(run.status, run.stderr).toBe(3);
	expect(run.stderr).toContain(
		`seed: ${NOINIT_ORIGIN} already has a Village; the demo seed only fills an empty Installation`,
	);

	const after = await auditLog(api);
	await api.dispose();
	const known = new Set(before.map((row) => row.id));
	const added = after.filter((row) => !known.has(row.id));
	expect(
		added.filter((row) => !SESSION_ACTIONS.has(row.action)),
		"entries the refused run added",
	).toEqual([]);
	const total = (rows: AuditRow[]) =>
		rows.filter((row) => !SESSION_ACTIONS.has(row.action)).length;
	expect(total(after)).toBe(total(before));
});
