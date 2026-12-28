import type {
	AuditRow,
	ResidentData,
	ShownChange,
} from "@/api/generated/model";
import { versionLabel } from "./apbdes";

// Indonesian names for the `action` and `object_type` strings the API records
// in the audit log. `audit-labels.test.ts` compares both tables with the API
// source, so a new action or object type cannot ship without a label.
export const ACTION_LABELS: Record<string, string> = {
	create: "Membuat",
	update: "Mengubah",
	publish: "Menerbitkan",
	unpublish: "Membatalkan terbit",
	submit: "Mengajukan",
	withdraw: "Menarik kembali",
	deactivate: "Menonaktifkan",
	reactivate: "Mengaktifkan kembali",
	delete: "Menghapus",
	sign_in: "Masuk",
	sign_out: "Keluar",
	reauthenticate: "Konfirmasi ulang",
	issue_access_link: "Membuat tautan akses",
	reveal: "Melihat nomor",
	print: "Mencetak",
	import: "Mengimpor",
};

// What only ever happens to residents' data.
const RESIDENT_ACTIONS = ["reveal", "print", "import"];

/** The actions the log can be filtered by: nothing about residents while off. */
export function actionsToFilter(residentData: ResidentData): string[] {
	return Object.keys(ACTION_LABELS).filter(
		(action) => residentData !== "off" || !RESIDENT_ACTIONS.includes(action),
	);
}

export const OBJECT_LABELS: Record<string, string> = {
	user: "Pengguna",
	role: "Peran",
	village: "Desa",
	media_asset: "Media",
	passkey: "Passkey",
	region_unit: "Wilayah",
	position: "Jabatan",
	official: "Perangkat desa",
	tenure: "Masa jabatan",
	institution: "Lembaga",
	category: "Kategori",
	contact_category: "Kategori kontak",
	landmark: "Titik penting",
	indeks_desa_edition: "Indeks Desa",
	news_post: "Berita",
	announcement: "Pengumuman",
	event: "Agenda",
	page: "Halaman",
	album: "Album",
	important_contact: "Kontak penting",
	transparency_document: "Dokumen transparansi",
	apbdes_version: "APBDes",
	apbdes_realisation: "Realisasi APBDes",
	partner: "Mitra",
	quick_link: "Tautan cepat",
	resident: "Penduduk",
	family: "Keluarga",
	rt_check: "Pemeriksaan RT",
	resident_import: "Impor penduduk",
	baseline: "Data awal penduduk",
	population_print: "Cetakan kependudukan",
	population_change: "Perubahan penduduk",
	temporary_stay: "Penduduk sementara",
	recap_month: "Rekapitulasi bulanan",
};

function labelFrom(table: Record<string, string>, key: string): string {
	return Object.hasOwn(table, key) ? (table[key] ?? key) : key;
}

export function actionLabel(action: string): string {
	return labelFrom(ACTION_LABELS, action);
}

export function objectLabel(objectType: string): string {
	return labelFrom(OBJECT_LABELS, objectType);
}

/** One side of a change as the table of changes shows it. */
export function changeValue(
	change: ShownChange,
	side: "before" | "after",
): string {
	if (change.hidden) return "disembunyikan";
	const value = change[side];
	if (value === null || value === undefined) return "—";
	return typeof value === "string" ? value : JSON.stringify(value);
}

/** What an entry is about: a kind of thing, and which one. */
export interface AuditSubject {
	kind: string;
	name: string | null;
}

const PROPER_NAMES = /^(APBDes|Indeks Desa)/;

// A label as it reads inside a sentence: "tautan cepat", but "Indeks Desa".
function inSentence(label: string): string {
	return PROPER_NAMES.test(label)
		? label
		: label.charAt(0).toLowerCase() + label.slice(1);
}

const only = (kind: string): AuditSubject => ({ kind, name: null });

const SEMESTERS: Record<string, string> = { "1": "I", "2": "II" };

// The summaries that say more than "did this to that". The API words them in
// English and the log can never be rewritten, so they are worded again here.
// `audit-labels.test.ts` fails on a summary in the API source it does not know.
const WORDINGS: [
	RegExp,
	(kind: string, ...found: string[]) => AuditSubject | null,
][] = [
	[/^.+ signed out$/, () => null],
	[/^.+ signed in$/, () => only("Dengan kata sandi")],
	[/^.+ confirmed their password$/, () => only("Dengan kata sandi")],
	[/^.+ with a passkey$/, () => only("Dengan passkey")],
	[
		/^Set a password with an Access Link$/,
		() => only("Kata sandi lewat tautan akses"),
	],
	[/^Issued an Access Link for (.+)$/, (kind, name = "") => ({ kind, name })],
	[
		/^Removed all passkeys of (.+)$/,
		(_, name = "") => ({ kind: "Semua passkey pengguna", name }),
	],
	[
		/^Retried processing of (.+)$/,
		(_, name = "") => ({ kind: "Hasil olahan berkas", name }),
	],
	[/^Uploaded image (.+)$/, (_, name = "") => ({ kind: "Foto", name })],
	[/^Uploaded document (.+)$/, (_, name = "") => ({ kind: "Berkas", name })],
	[/^Home hero updated$/, () => only("Foto pembuka")],
	[/^Head's welcome updated$/, () => only("Sambutan Kepala Desa")],
	[/^Village profile updated$/, () => only("Profil desa")],
	[/^Village settings updated$/, () => only("Pengaturan desa")],
	[/^Village map updated$/, () => only("Peta desa")],
	[/^Village boundary replaced$/, () => only("Batas wilayah desa")],
	[/^Village boundary removed$/, () => only("Batas wilayah desa, dihapus")],
	[
		/^Village initialised from code (.+)$/,
		(kind, name = "") => ({ kind: `${kind} dengan kode`, name }),
	],
	[/^Event cancelled$/, () => only("Status agenda, dibatalkan")],
	[/^Event reinstated$/, () => only("Status agenda, tidak jadi batal")],
	[/^Album photos reordered$/, () => only("Urutan foto album")],
	[
		/^Added (\d+) photos to album (.+)$/,
		(kind, count = "", name = "") => ({
			kind,
			name: `${name}, tambah ${count} foto`,
		}),
	],
	[
		/^Removed a photo from album (.+)$/,
		(kind, name = "") => ({ kind, name: `${name}, hapus satu foto` }),
	],
	[
		/^Changed a photo caption in album (.+)$/,
		(kind, name = "") => ({ kind, name: `${name}, keterangan foto` }),
	],
	// The log never says whose data it was, so these name only the kind.
	[/^Revealed the numbers of a (?:family|resident)$/, (kind) => only(kind)],
	[
		/^Matched the number of a (?:family|resident) in a search$/,
		(kind) => only(`${kind}, nomor cocok saat mencari`),
	],
	[
		/^Moved a resident to another family$/,
		(kind) => only(`${kind}, pindah keluarga`),
	],
	[
		/^Reordered the members of a family$/,
		() => only("Urutan anggota keluarga"),
	],
	[/^Checked an RT on paper$/, (kind) => only(`${kind}, sudah diperiksa`)],
	[/^Cleared the check of an RT$/, (kind) => only(`${kind}, tanda dicabut`)],
	[/^Locked the Baseline$/, (kind) => only(`${kind}, dikunci`)],
	[/^Unlocked the Baseline$/, (kind) => only(`${kind}, penguncian dibatalkan`)],
	[/^Closed a month$/, (kind) => only(`${kind}, ditutup`)],
	[/^Reopened a month$/, (kind) => only(`${kind}, dibuka kembali`)],
	[/^Marked a month as sent$/, (kind) => only(`${kind}, terkirim`)],
	[/^Recorded a birth$/, () => only("Catatan kelahiran")],
	[/^Recorded a death$/, () => only("Catatan kematian")],
	[/^Recorded an arrival$/, () => only("Catatan kedatangan")],
	[/^Recorded a departure$/, () => only("Catatan kepindahan")],
	[/^Recorded an internal move$/, () => only("Catatan pindah RT")],
	[
		/^Recorded a split or join$/,
		() => only("Catatan pisah atau gabung keluarga"),
	],
	[/^Voided a birth$/, () => only("Catatan kelahiran, dibatalkan")],
	[/^Voided a death$/, () => only("Catatan kematian, dibatalkan")],
	[/^Voided an arrival$/, () => only("Catatan kedatangan, dibatalkan")],
	[/^Voided a departure$/, () => only("Catatan kepindahan, dibatalkan")],
	[/^Voided an internal move$/, () => only("Catatan pindah RT, dibatalkan")],
	[
		/^Voided a split or join$/,
		() => only("Catatan pisah atau gabung keluarga, dibatalkan"),
	],
	[/^Recorded a temporary stay$/, (kind) => only(kind)],
	[/^Corrected a temporary stay$/, (kind) => only(kind)],
	[/^Ended a temporary stay$/, (kind) => only(`${kind}, sudah pergi`)],
	[/^Voided a temporary stay$/, (kind) => only(`${kind}, dibatalkan`)],
	[/^Revealed the number of a temporary stay$/, (kind) => only(kind)],
	[/^Imported residents from a file$/, () => only("Penduduk dari berkas")],
	[/^Printed a Check List$/, () => only("Daftar periksa RT")],
	[/^Printed a resident list$/, () => only("Daftar penduduk")],
	[/^Printed a resident's data$/, () => only("Data dan riwayat warga")],
	[
		/^Printed a Monthly Recap$/,
		() => only("Buku rekapitulasi jumlah penduduk"),
	],
	[/^Printed a Mutation Register$/, () => only("Buku mutasi penduduk")],
	[/^Printed a Resident Register$/, () => only("Buku induk penduduk")],
	[
		/^Printed a Temporary Stay Register$/,
		() => only("Buku penduduk sementara"),
	],
	[/^Tenure ended$/, (kind) => only(`${kind}, diakhiri`)],
	[/^\w+ tenure of (.+)$/, (kind, name = "") => ({ kind, name })],
	[
		/^\w+ APBDes (\d+) version (\d+)$/,
		(_, year = "", version = "") => ({
			kind: versionLabel(Number(version)),
			name: year,
		}),
	],
	[
		/^\w+ APBDes (\d+) realisation of semester (\d)$/,
		(_, year = "", semester = "") => ({
			kind: "Realisasi APBDes",
			name: `${year} Semester ${SEMESTERS[semester] ?? semester}`,
		}),
	],
];

// What the API calls an object type in a summary: "quick link".
function nounOf(objectType: string): string {
	return objectType === "region_unit"
		? "hamlet"
		: objectType.replaceAll("_", " ");
}

/**
 * What an entry is about, in Indonesian. `null` when that is the actor, as in
 * "signed out". A summary it does not know is shown as it is.
 */
export function auditSubject({
	object_type,
	object_id,
	summary,
}: Pick<
	AuditRow,
	"object_type" | "object_id" | "summary"
>): AuditSubject | null {
	const kind = objectLabel(object_type);
	if (object_id === "order") return only(`Urutan ${inSentence(kind)}`);
	for (const [pattern, word] of WORDINGS) {
		const found = pattern.exec(summary);
		if (found) return word(kind, ...found.slice(1));
	}
	const noun = nounOf(object_type);
	const address = `Changed the address of ${noun} `;
	if (summary.startsWith(address)) {
		return {
			kind: `Alamat ${inSentence(kind)}`,
			name: summary.slice(address.length),
		};
	}
	// "Created quick link Kontak": the action already says "Created".
	const rest = summary.replace(/^[A-Z][a-z]+(ed|ew) /, "");
	if (rest === noun) return only(kind);
	return {
		kind,
		name: rest.startsWith(`${noun} `) ? rest.slice(noun.length + 1) : rest,
	};
}

/** An entry as the rest of a sentence about its actor: "membuat berita …". */
export function auditSentence(
	entry: Pick<AuditRow, "action" | "object_type" | "object_id" | "summary">,
): string {
	const subject = auditSubject(entry);
	return [
		inSentence(actionLabel(entry.action)),
		subject && inSentence(subject.kind),
		subject?.name,
	]
		.filter(Boolean)
		.join(" ");
}
