import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "@rstest/core";
import {
	ACTION_LABELS,
	actionLabel,
	actionsToFilter,
	auditSentence,
	auditSubject,
	changeValue,
	OBJECT_LABELS,
	objectLabel,
} from "./audit-labels";

const API_SRC = fileURLToPath(new URL("../../../api/src", import.meta.url));

function sources(dir: string): string[] {
	return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
		const path = join(dir, entry.name);
		if (entry.isDirectory()) return sources(path);
		return entry.name.endsWith(".rs") ? [path] : [];
	});
}

// Source text with each file's unit tests cut off, which may use made-up values.
function productionSources(): string[] {
	return sources(API_SRC).map(
		(file) => readFileSync(file, "utf8").split("#[cfg(test)]")[0] ?? "",
	);
}

function actions(): string[] {
	const audit = readFileSync(join(API_SRC, "audit.rs"), "utf8");
	const fn = /pub const fn as_str[\s\S]*?\n {4}\}\n/.exec(audit)?.[0] ?? "";
	return [...fn.matchAll(/=> "([a-z_]+)"/g)].map((m) => m[1] as string);
}

function objectTypes(): string[] {
	const found = new Set<string>();
	for (const text of productionSources()) {
		for (const m of text.matchAll(/\bobject_type: "([a-z_]+)"/g)) {
			found.add(m[1] as string);
		}
	}
	return [...found];
}

// The summaries in the API source, with every value written as `{}`:
// "Created quick link {}".
function summaries(): string[] {
	const worded =
		/"((?:(?:[A-Z][a-z]+(?:ed|ew)|Set|Head's|Home|Village|Album|Event|Tenure) |\{(?:verb|list)?\} (?:signed|confirmed|reordered|[a-z{]))[^"\n]*)"/g;
	const found = new Set<string>();
	for (const text of productionSources()) {
		if (!/AuditAction|const SUMMARY|sudo::reopen|record_reorder/.test(text))
			continue;
		const code = text
			.replace(/^\s*(?:\/\/|#\[|\().*$/gm, "")
			.replace(/concat!\("([^"]*)", \$noun, "([^"]*)"\)/g, '"$1{}$2"');
		for (const [, summary = ""] of code.matchAll(worded)) {
			// What utoipa says about an answer reads like a summary too.
			if (/\(code |;/.test(summary)) continue;
			found.add(summary.replace(/\{[a-z_]*\}/g, "{}"));
		}
	}
	return [...found].sort();
}

// Every one of those summaries, with an entry it makes and how that reads.
const EXAMPLES: Record<
	string,
	[object: string, summary: string, reads: string | null][]
> = {
	"Added {} photos to album {}": [
		[
			"album",
			"Added 3 photos to album Gotong royong",
			"Album Gotong royong, tambah 3 foto",
		],
	],
	"Album photos reordered": [
		["album", "Album photos reordered", "Urutan foto album"],
	],
	"Changed a photo caption in album {}": [
		[
			"album",
			"Changed a photo caption in album Panen",
			"Album Panen, keterangan foto",
		],
	],
	"Checked an RT on paper": [
		["rt_check", "Checked an RT on paper", "Pemeriksaan RT, sudah diperiksa"],
	],
	"Changed the address of {} {}": [
		[
			"news_post",
			"Changed the address of news post Jalan baru",
			"Alamat berita Jalan baru",
		],
	],
	"Cleared the check of an RT": [
		["rt_check", "Cleared the check of an RT", "Pemeriksaan RT, tanda dicabut"],
	],
	"Created APBDes {} version {}": [
		["apbdes_version", "Created APBDes 2026 version 1", "APBDes 2026"],
		[
			"apbdes_version",
			"Created APBDes 2026 version 2",
			"APBDes Perubahan 2026",
		],
	],
	"Created album {}": [["album", "Created album Panen", "Album Panen"]],
	"Created announcement {}": [
		["announcement", "Created announcement Posyandu", "Pengumuman Posyandu"],
	],
	"Created event {}": [["event", "Created event Rapat RT", "Agenda Rapat RT"]],
	"Created family": [["family", "Created family", "Keluarga"]],
	"Created hamlet {}": [
		["region_unit", "Created hamlet Makmur", "Wilayah Makmur"],
	],
	"Created important contact {}": [
		[
			"important_contact",
			"Created important contact Puskesmas",
			"Kontak penting Puskesmas",
		],
	],
	"Created indeks desa edition {}": [
		[
			"indeks_desa_edition",
			"Created indeks desa edition 2026",
			"Indeks Desa 2026",
		],
	],
	"Created institution {}": [
		["institution", "Created institution PKK", "Lembaga PKK"],
	],
	"Created landmark {}": [
		["landmark", "Created landmark Pasar", "Titik penting Pasar"],
	],
	"Created news post {}": [
		["news_post", "Created news post Jalan baru", "Berita Jalan baru"],
	],
	"Created official {}": [
		["official", "Created official Siti", "Perangkat desa Siti"],
	],
	"Created page {}": [["page", "Created page Sejarah", "Halaman Sejarah"]],
	"Created partner {}": [["partner", "Created partner Bank", "Mitra Bank"]],
	"Created position {}": [
		["position", "Created position Kaur Umum", "Jabatan Kaur Umum"],
	],
	"Created quick link {}": [
		["quick_link", "Created quick link Kontak", "Tautan cepat Kontak"],
	],
	"Created resident": [["resident", "Created resident", "Penduduk"]],
	"Created role {}": [["role", "Created role Penulis", "Peran Penulis"]],
	"Created tenure of {}": [
		["tenure", "Created tenure of Siti Aminah", "Masa jabatan Siti Aminah"],
	],
	"Created transparency document {}": [
		[
			"transparency_document",
			"Created transparency document RKPDes 2026",
			"Dokumen transparansi RKPDes 2026",
		],
	],
	"Created user {}": [["user", "Created user budi", "Pengguna budi"]],
	"Created {} {}": [
		["region_unit", "Created RW 2", "Wilayah RW 2"],
		["category", "Created category Umum", "Kategori Umum"],
	],
	"Deactivated user {}": [["user", "Deactivated user budi", "Pengguna budi"]],
	"Deleted APBDes {} realisation of semester {}": [
		[
			"apbdes_realisation",
			"Deleted APBDes 2026 realisation of semester 2",
			"Realisasi APBDes 2026 Semester II",
		],
	],
	"Deleted APBDes {} version {}": [
		[
			"apbdes_version",
			"Deleted APBDes 2026 version 3",
			"APBDes Perubahan ke-2 2026",
		],
	],
	"Deleted family": [["family", "Deleted family", "Keluarga"]],
	"Deleted indeks desa edition {}": [
		[
			"indeks_desa_edition",
			"Deleted indeks desa edition 2022",
			"Indeks Desa 2022",
		],
	],
	"Deleted institution {}": [
		["institution", "Deleted institution PKK", "Lembaga PKK"],
	],
	"Deleted partner {}": [["partner", "Deleted partner Bank", "Mitra Bank"]],
	"Deleted passkey {}": [
		["passkey", "Deleted passkey Laptop", "Passkey Laptop"],
	],
	"Deleted quick link {}": [
		["quick_link", "Deleted quick link Kontak", "Tautan cepat Kontak"],
	],
	"Deleted resident": [["resident", "Deleted resident", "Penduduk"]],
	"Deleted role {}": [["role", "Deleted role Penulis", "Peran Penulis"]],
	"Deleted {}": [["region_unit", "Deleted RT 4", "Wilayah RT 4"]],
	"Deleted {} {}": [
		["event", "Deleted event Rapat RT", "Agenda Rapat RT"],
		[
			"important_contact",
			"Deleted important contact Puskesmas",
			"Kontak penting Puskesmas",
		],
	],
	"Edited role {}": [["role", "Edited role Penulis", "Peran Penulis"]],
	"Edited user {}": [["user", "Edited user budi", "Pengguna budi"]],
	"Event cancelled": [
		["event", "Event cancelled", "Status agenda, dibatalkan"],
	],
	"Event reinstated": [
		["event", "Event reinstated", "Status agenda, tidak jadi batal"],
	],
	"Head's welcome updated": [
		["village", "Head's welcome updated", "Sambutan Kepala Desa"],
	],
	"Home hero updated": [["village", "Home hero updated", "Foto pembuka"]],
	"Imported residents from a file": [
		[
			"resident_import",
			"Imported residents from a file",
			"Penduduk dari berkas",
		],
	],
	"Issued an Access Link for {}": [
		["user", "Issued an Access Link for budi", "Pengguna budi"],
	],
	"Locked the Baseline": [
		["baseline", "Locked the Baseline", "Data awal penduduk, dikunci"],
	],
	"Closed a month": [
		["recap_month", "Closed a month", "Rekapitulasi bulanan, ditutup"],
	],
	"Marked a month as sent": [
		["recap_month", "Marked a month as sent", "Rekapitulasi bulanan, terkirim"],
	],
	"Reopened a month": [
		["recap_month", "Reopened a month", "Rekapitulasi bulanan, dibuka kembali"],
	],
	"Moved a resident to another family": [
		[
			"resident",
			"Moved a resident to another family",
			"Penduduk, pindah keluarga",
		],
	],
	"Matched the number of a resident in a search": [
		[
			"resident",
			"Matched the number of a resident in a search",
			"Penduduk, nomor cocok saat mencari",
		],
	],
	"Matched the number of a family in a search": [
		[
			"family",
			"Matched the number of a family in a search",
			"Keluarga, nomor cocok saat mencari",
		],
	],
	"Printed a Check List": [
		["population_print", "Printed a Check List", "Daftar periksa RT"],
	],
	"Printed a Monthly Recap": [
		[
			"population_print",
			"Printed a Monthly Recap",
			"Buku rekapitulasi jumlah penduduk",
		],
	],
	"Printed a Resident Register": [
		["population_print", "Printed a Resident Register", "Buku induk penduduk"],
	],
	"Printed a Temporary Stay Register": [
		[
			"population_print",
			"Printed a Temporary Stay Register",
			"Buku penduduk sementara",
		],
	],
	"Printed a Mutation Register": [
		["population_print", "Printed a Mutation Register", "Buku mutasi penduduk"],
	],
	"Printed a resident list": [
		["population_print", "Printed a resident list", "Daftar penduduk"],
	],
	"Printed a resident's data": [
		["population_print", "Printed a resident's data", "Data dan riwayat warga"],
	],
	"Reactivated user {}": [["user", "Reactivated user budi", "Pengguna budi"]],
	"Recorded a birth": [
		["population_change", "Recorded a birth", "Catatan kelahiran"],
	],
	"Recorded a death": [
		["population_change", "Recorded a death", "Catatan kematian"],
	],
	"Recorded a departure": [
		["population_change", "Recorded a departure", "Catatan kepindahan"],
	],
	"Recorded a temporary stay": [
		["temporary_stay", "Recorded a temporary stay", "Penduduk sementara"],
	],
	"Corrected a temporary stay": [
		["temporary_stay", "Corrected a temporary stay", "Penduduk sementara"],
	],
	"Ended a temporary stay": [
		[
			"temporary_stay",
			"Ended a temporary stay",
			"Penduduk sementara, sudah pergi",
		],
	],
	"Recorded a split or join": [
		[
			"population_change",
			"Recorded a split or join",
			"Catatan pisah atau gabung keluarga",
		],
	],
	"Recorded an arrival": [
		["population_change", "Recorded an arrival", "Catatan kedatangan"],
	],
	"Recorded an internal move": [
		["population_change", "Recorded an internal move", "Catatan pindah RT"],
	],
	"Registered passkey {}": [
		["passkey", "Registered passkey HP kantor", "Passkey HP kantor"],
	],
	"Removed a photo from album {}": [
		[
			"album",
			"Removed a photo from album Panen",
			"Album Panen, hapus satu foto",
		],
	],
	"Removed all passkeys of {}": [
		["passkey", "Removed all passkeys of budi", "Semua passkey pengguna budi"],
	],
	"Reordered the members of a family": [
		["family", "Reordered the members of a family", "Urutan anggota keluarga"],
	],
	"Retried processing of {}": [
		[
			"media_asset",
			"Retried processing of sawah.jpg",
			"Hasil olahan berkas sawah.jpg",
		],
	],
	"Revealed the number of a temporary stay": [
		[
			"temporary_stay",
			"Revealed the number of a temporary stay",
			"Penduduk sementara",
		],
	],
	"Revealed the numbers of a family": [
		["family", "Revealed the numbers of a family", "Keluarga"],
	],
	"Revealed the numbers of a resident": [
		["resident", "Revealed the numbers of a resident", "Penduduk"],
	],
	"Saved APBDes {} realisation of semester {}": [
		[
			"apbdes_realisation",
			"Saved APBDes 2026 realisation of semester 1",
			"Realisasi APBDes 2026 Semester I",
		],
	],
	"Set a password with an Access Link": [
		[
			"user",
			"Set a password with an Access Link",
			"Kata sandi lewat tautan akses",
		],
	],
	"Tenure ended": [["tenure", "Tenure ended", "Masa jabatan, diakhiri"]],
	"Unlocked the Baseline": [
		[
			"baseline",
			"Unlocked the Baseline",
			"Data awal penduduk, penguncian dibatalkan",
		],
	],
	"Updated APBDes {} version {}": [
		["apbdes_version", "Updated APBDes 2025 version 1", "APBDes 2025"],
	],
	"Updated album {}": [["album", "Updated album Panen", "Album Panen"]],
	"Updated announcement {}": [
		["announcement", "Updated announcement Posyandu", "Pengumuman Posyandu"],
	],
	"Updated event {}": [["event", "Updated event Rapat RT", "Agenda Rapat RT"]],
	"Updated family": [["family", "Updated family", "Keluarga"]],
	"Updated important contact {}": [
		[
			"important_contact",
			"Updated important contact Puskesmas",
			"Kontak penting Puskesmas",
		],
	],
	"Updated indeks desa edition {}": [
		[
			"indeks_desa_edition",
			"Updated indeks desa edition 2026",
			"Indeks Desa 2026",
		],
	],
	"Updated institution {}": [
		["institution", "Updated institution PKK", "Lembaga PKK"],
	],
	"Updated landmark {}": [
		["landmark", "Updated landmark Pasar", "Titik penting Pasar"],
	],
	"Updated news post {}": [
		["news_post", "Updated news post Jalan baru", "Berita Jalan baru"],
	],
	"Updated official {}": [
		["official", "Updated official Siti", "Perangkat desa Siti"],
	],
	"Updated page {}": [["page", "Updated page Sejarah", "Halaman Sejarah"]],
	"Updated partner {}": [["partner", "Updated partner Bank", "Mitra Bank"]],
	"Updated position {}": [
		["position", "Updated position Kaur Umum", "Jabatan Kaur Umum"],
	],
	"Updated quick link {}": [
		["quick_link", "Updated quick link Kontak", "Tautan cepat Kontak"],
	],
	"Updated resident": [["resident", "Updated resident", "Penduduk"]],
	"Updated tenure of {}": [
		["tenure", "Updated tenure of Siti Aminah", "Masa jabatan Siti Aminah"],
	],
	"Updated transparency document {}": [
		[
			"transparency_document",
			"Updated transparency document RKPDes 2026",
			"Dokumen transparansi RKPDes 2026",
		],
	],
	"Updated {} {}": [
		[
			"contact_category",
			"Updated contact category Darurat",
			"Kategori kontak Darurat",
		],
	],
	"Updated {}": [
		["region_unit", "Updated Makmur", "Wilayah Makmur"],
		["region_unit", "Updated RW 2", "Wilayah RW 2"],
	],
	"Uploaded {} {}": [
		["media_asset", "Uploaded image sawah.jpg", "Foto sawah.jpg"],
		["media_asset", "Uploaded document rkp.pdf", "Berkas rkp.pdf"],
	],
	"Village boundary removed": [
		["village", "Village boundary removed", "Batas wilayah desa, dihapus"],
	],
	"Village boundary replaced": [
		["village", "Village boundary replaced", "Batas wilayah desa"],
	],
	"Village initialised from code {}": [
		[
			"village",
			"Village initialised from code 14.05.03.2002",
			"Desa dengan kode 14.05.03.2002",
		],
	],
	"Village map updated": [["village", "Village map updated", "Peta desa"]],
	"Village profile updated": [
		["village", "Village profile updated", "Profil desa"],
	],
	"Village settings updated": [
		["village", "Village settings updated", "Pengaturan desa"],
	],
	"{} landmark {}": [
		["landmark", "Deactivated landmark Pasar", "Titik penting Pasar"],
	],
	"{} official {}": [
		["official", "Reactivated official Siti", "Perangkat desa Siti"],
	],
	"{} position {}": [
		["position", "Deactivated position Kaur Umum", "Jabatan Kaur Umum"],
	],
	"Voided a birth": [
		["population_change", "Voided a birth", "Catatan kelahiran, dibatalkan"],
	],
	"Voided a death": [
		["population_change", "Voided a death", "Catatan kematian, dibatalkan"],
	],
	"Voided a departure": [
		[
			"population_change",
			"Voided a departure",
			"Catatan kepindahan, dibatalkan",
		],
	],
	"Voided a temporary stay": [
		[
			"temporary_stay",
			"Voided a temporary stay",
			"Penduduk sementara, dibatalkan",
		],
	],
	"Voided a split or join": [
		[
			"population_change",
			"Voided a split or join",
			"Catatan pisah atau gabung keluarga, dibatalkan",
		],
	],
	"Voided an arrival": [
		[
			"population_change",
			"Voided an arrival",
			"Catatan kedatangan, dibatalkan",
		],
	],
	"Voided an internal move": [
		[
			"population_change",
			"Voided an internal move",
			"Catatan pindah RT, dibatalkan",
		],
	],
	"{} reordered": [
		["quick_link", "Quick links reordered", "Urutan tautan cepat"],
		["region_unit", "Hamlets reordered", "Urutan wilayah"],
	],
	"{} {}": [["region_unit", "Deactivated RT 4", "Wilayah RT 4"]],
	"{} {} {}": [
		["page", "Published page Sejarah", "Halaman Sejarah"],
		["news_post", "Withdrew news post Jalan baru", "Berita Jalan baru"],
		["album", "Submitted album Panen", "Album Panen"],
	],
	"{} confirmed their identity with a passkey": [
		["user", "budi confirmed their identity with a passkey", "Dengan passkey"],
	],
	"{} confirmed their password": [
		["user", "budi confirmed their password", "Dengan kata sandi"],
	],
	"{} signed in": [["user", "budi signed in", "Dengan kata sandi"]],
	"{} signed in with a passkey": [
		["user", "budi signed in with a passkey", "Dengan passkey"],
	],
	"{} signed out": [["user", "budi signed out", null]],
};

function reads(object_type: string, summary: string): string | null {
	const subject = auditSubject({
		object_type,
		object_id:
			summary.endsWith("s reordered") && object_type !== "album"
				? "order"
				: "1",
		summary,
	});
	if (!subject) return null;
	return [subject.kind, subject.name].filter(Boolean).join(" ");
}

describe("audit labels", () => {
	it("labels every action the API can record", () => {
		const found = actions();
		// A sanity floor: the scan found the actions the API is known to record.
		for (const known of ["create", "update", "sign_in", "issue_access_link"]) {
			expect(found, `scan missed ${known}`).toContain(known);
		}
		expect(found.filter((a) => !Object.hasOwn(ACTION_LABELS, a))).toEqual([]);
	});

	it("labels every object type the API records", () => {
		const found = objectTypes();
		for (const known of ["user", "role", "village", "media_asset"]) {
			expect(found, `scan missed ${known}`).toContain(known);
		}
		expect(found.filter((t) => !Object.hasOwn(OBJECT_LABELS, t))).toEqual([]);
	});

	// No entry is written with these yet, so the scan above cannot ask for them.
	it("labels the kinds of record about residents", () => {
		expect(
			[
				"resident",
				"family",
				"rt_check",
				"resident_import",
				"population_print",
			].map(objectLabel),
		).toEqual([
			"Penduduk",
			"Keluarga",
			"Pemeriksaan RT",
			"Impor penduduk",
			"Cetakan kependudukan",
		]);
	});

	it("falls back to the raw key", () => {
		expect(actionLabel("deactivate")).toBe("Menonaktifkan");
		expect(actionLabel("brand_new")).toBe("brand_new");
		expect(objectLabel("media_asset")).toBe("Media");
		expect(objectLabel("constructor")).toBe("constructor");
	});

	it("has an example of every summary the API records", () => {
		const found = summaries();
		// A sanity floor, as above.
		for (const known of ["Created quick link {}", "Event cancelled"]) {
			expect(found, `scan missed ${known}`).toContain(known);
		}
		expect(found.filter((s) => !Object.hasOwn(EXAMPLES, s))).toEqual([]);
	});

	it("tells in Indonesian what each summary is about", () => {
		for (const [object, summary, expected] of Object.values(EXAMPLES).flat()) {
			expect(reads(object, summary), summary).toBe(expected);
		}
	});

	it("shows a summary it does not know as it is", () => {
		expect(reads("quick_link", "Something else happened")).toBe(
			"Tautan cepat Something else happened",
		);
	});

	it("tells an entry as the rest of a sentence", () => {
		const entry = { object_id: "1", object_type: "quick_link" };
		expect(
			auditSentence({
				...entry,
				action: "create",
				summary: "Created quick link Kontak",
			}),
		).toBe("membuat tautan cepat Kontak");
		expect(
			auditSentence({
				...entry,
				object_id: "order",
				action: "update",
				summary: "Quick links reordered",
			}),
		).toBe("mengubah urutan tautan cepat");
		expect(
			auditSentence({
				...entry,
				object_type: "indeks_desa_edition",
				action: "delete",
				summary: "Deleted indeks desa edition 2022",
			}),
		).toBe("menghapus Indeks Desa 2022");
		expect(
			auditSentence({
				...entry,
				object_type: "user",
				action: "sign_out",
				summary: "budi signed out",
			}),
		).toBe("keluar");
	});
});

describe("changeValue", () => {
	it("says that a value is hidden", () => {
		const change = { field: "name", before: null, after: null, hidden: true };
		expect(changeValue(change, "before")).toBe("disembunyikan");
		expect(changeValue(change, "after")).toBe("disembunyikan");
	});

	it("shows text as it is, a dash for nothing and the rest as JSON", () => {
		const change = { field: "x", before: null, after: ["a"], hidden: false };
		expect(changeValue(change, "before")).toBe("—");
		expect(changeValue(change, "after")).toBe('["a"]');
		expect(changeValue({ ...change, after: "teks" }, "after")).toBe("teks");
	});
});

describe("actionsToFilter", () => {
	it("offers what only happens to residents when their data is on", () => {
		const residents = ["reveal", "print", "import"];
		const all = Object.keys(ACTION_LABELS);
		expect(actionsToFilter("demo")).toEqual(all);
		expect(actionsToFilter("real")).toEqual(all);
		expect(actionsToFilter("off")).toEqual(
			all.filter((action) => !residents.includes(action)),
		);
	});
});
