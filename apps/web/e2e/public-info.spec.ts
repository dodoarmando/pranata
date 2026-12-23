import { expect, test } from "@playwright/test";
import { SEED } from "./seed/site-seed";

// D-06: the public site is built for a phone first, so every test here runs
// at 390x844.
test.use({ viewport: { width: 390, height: 844 } });

const { apbdes, document: doc, sharedDocument, contacts, settings } = SEED;
// Another spec may add an APBDes year, so the seeded year is asked for.
const YEAR = String(apbdes.year);
// A word that occurs in the title of the first seeded News Post.
const WORD = "musyawarah";

test("apbdes shows version, totals and realisation", async ({ page }) => {
	await page.goto(`/apbdes?tahun=${YEAR}`);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		`APBDes Tahun ${YEAR}`,
	);
	await expect(page.locator("main")).toContainText(
		"Versi awal, ditetapkan 10 Januari 2026",
	);
	// The seeded totals: 1.970.000.000 in, 1.970.000.000 out, no financing.
	const budget = page.getByRole("region", { name: "Anggaran" });
	const income = budget.locator("table", { hasText: "Jumlah pendapatan" });
	await expect(income).toContainText("Rp 1.970.000.000");
	await expect(income).toContainText("Dana Desa");
	await expect(income).toContainText("Rp 900.000.000");
	const spending = budget.locator("table", { hasText: "Jumlah belanja" });
	await expect(spending).toContainText("Rp 1.970.000.000");
	await expect(budget).toContainText("Pembiayaan netto");

	const realisation = page.getByRole("region", {
		name: "Realisasi Semester I",
	});
	await expect(realisation).toBeVisible();
	await expect(realisation).toContainText("Rp 1.133.000.000");
	// 380 of 700 million for governance: 54,3%.
	await expect(
		realisation.getByRole("row", { name: /Penyelenggaraan Pemerintahan/ }),
	).toContainText("54,3%");
});

test("document link downloads the pdf", async ({ page, request }) => {
	await page.goto(`/dokumen?jenis=apbdes&tahun=${doc.fiscalYear}`);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText("Dokumen");
	const link = page.getByRole("link", { name: `Unduh ${doc.title}` });
	await expect(link).toHaveCount(1);
	await expect(link).toHaveAttribute("download", /\.pdf$/);
	const href = await link.getAttribute("href");
	const response = await request.get(href ?? "");
	expect(response.status()).toBe(200);
	expect(response.headers()["content-type"]).toContain("application/pdf");

	// Another type holds none of it.
	await page.goto("/dokumen?jenis=rpjmdes");
	await expect(
		page.getByRole("link", { name: `Unduh ${doc.title}` }),
	).toHaveCount(0);
});

// Guards that both documents render. It does not guard their unique keys, which
// a server-rendered load never exercises: list-keys.test.ts does.
test("documents sharing a file both show", async ({ page }) => {
	await page.goto(`/dokumen?tahun=${doc.fiscalYear}`);
	const list = page.getByRole("main");
	for (const { title } of [doc, sharedDocument]) {
		await expect(
			list.getByRole("heading", { name: title, level: 2 }),
		).toHaveCount(1);
	}
	// The home section lists the newest three, so both show there too.
	await page.goto("/");
	const section = page.getByRole("region", { name: "Dokumen terbaru" });
	for (const { title } of [doc, sharedDocument]) {
		await expect(section.getByRole("heading", { name: title })).toHaveCount(1);
	}
});

test("contacts call by tel and open the map", async ({ page, request }) => {
	await page.goto("/kontak");
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Kontak penting",
	);
	const group = page.getByRole("region", { name: contacts.category });
	await expect(group.getByRole("heading", { level: 2 })).toHaveText(
		contacts.category,
	);
	const [ambulance] = contacts.items;
	const call = group.getByRole("link", {
		name: new RegExp(`^Telepon ${ambulance?.title}`),
	});
	await expect(call).toHaveAttribute("href", `tel:${ambulance?.phone}`);

	const office = page.getByRole("complementary", { name: "Kantor desa" });
	await expect(office).toContainText(settings.office.address);
	await expect(office).toContainText(settings.office.phone);
	await expect(office).toContainText(settings.office.email);
	await expect(office).toContainText("Senin–Kamis");
	// The same link as the map's, when the office has a point.
	const map = (await (await request.get("/api/public/village/map")).json()) as {
		directions_url?: string | null;
	};
	const directions = office.getByRole("link", { name: /Buka di peta/ });
	if (map.directions_url)
		await expect(directions).toHaveAttribute("href", map.directions_url);
	else await expect(directions).toHaveCount(0);
});

test("search finds the seeded news", async ({ page }) => {
	await page.goto("/cari");
	await page.getByRole("searchbox", { name: "Kata yang dicari" }).fill(WORD);
	await page.getByRole("button", { name: "Cari" }).click();
	await expect(page).toHaveURL(/\/cari\?q=musyawarah/);
	await expect(page.getByRole("heading", { level: 1 })).toHaveText(
		"Hasil pencarian",
	);
	await expect(
		page.getByRole("searchbox", { name: "Kata yang dicari" }),
	).toHaveValue(WORD);
	const hit = page
		.locator("main .site-hits > li")
		.filter({ hasText: SEED.news[0]?.title });
	await expect(hit).toHaveCount(1);
	await expect(hit).toContainText("Berita");
	await expect(hit.getByRole("link")).toHaveAttribute(
		"href",
		/^\/berita\/[a-z0-9-]+$/,
	);
});

test("search tolerates odd input", async ({ request }) => {
	for (const q of ["", "a", "a".repeat(101), "!!!", '"apbdes', "ab\0"]) {
		const response = await request.get(`/cari?q=${encodeURIComponent(q)}`);
		expect(response.status(), `q=${q}`).toBe(200);
		expect(response.headers()["x-cache"], `q=${q}`).not.toBe("HIT");
	}
	const short = await request.get("/cari?q=a");
	expect(await short.text()).toContain("Ketik minimal 2 huruf.");
});

test("search kind chip narrows to documents", async ({ page }) => {
	await page.goto(`/cari?q=${encodeURIComponent(doc.title)}`);
	const hits = page.locator("main .site-hits > li");
	await expect(hits.filter({ hasText: doc.title }).first()).toBeVisible();
	const chips = page.getByRole("navigation", { name: "Saring jenis" });
	await chips.getByRole("link", { name: "Dokumen transparansi" }).click();
	await expect(page).toHaveURL(/jenis=dokumen/);
	const filtered = page.locator("main .site-hits > li");
	await expect(filtered.first()).toContainText(doc.title);
	for (const hit of await filtered.all())
		await expect(hit).toContainText("Dokumen transparansi");
	await expect(
		filtered.first().getByRole("link", { name: doc.title }),
	).toHaveAttribute("href", /^\/media\/.+\.pdf$/);
});
