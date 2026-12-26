import type { ImportCode, ImportLayout, WordList } from "@/api/generated/model";

export interface ImportLabel {
	// What is wrong, in a few words.
	title: string;
	// What to do now, for a code that keeps the Family from being taken over.
	refused?: string;
	// What became of it, for a code with which the Family is taken over.
	noted?: string;
	// What to do in the form of a refused Family, where `refused` does not say.
	inForm?: string;
	// About the Family and not about the person its line names.
	family?: true;
}

const CORRECT_NIK =
	"Betulkan NIK-nya dari kartu keluarga, atau kosongkan kalau belum tahu.";
const CORRECT_DATE = "Betulkan tanggal lahirnya dari kartu keluarga.";
const COMPARE = "Cocokkan dengan kartu keluarganya.";
const LEFT_EMPTY = "Isian itu dikosongkan. Isi dari kartu keluarganya.";
const NIK_EMPTY = "NIK-nya dikosongkan. Isi dari kartu keluarganya.";
const DATE_EMPTY =
	"Tanggal lahirnya dikosongkan. Isi dari kartu keluarganya, karena harus ada sebelum data awal dikunci.";
const AS_IN_FILE =
	"Dicatat seperti di berkas. Cocokkan dengan kartu keluarganya.";

export type ImportLabels = Readonly<Record<ImportCode, ImportLabel>>;

// The lines that are about no Family: a row that was not read as a person, and
// what is assumed of everyone in the file. Every report of the file has them,
// whatever has been taken over.
export const ABOUT_THE_FILE: ReadonlySet<ImportCode> = new Set<ImportCode>([
	"citizenship_assumed",
	"not_living_here",
]);

/**
 * What an import says about a person or a Family, in words for the office
 * staff. `term` is what the Village calls its Hamlets.
 */
export function importLabels(term: string): ImportLabels {
	const hamlet = term.toLowerCase();
	return {
		head_missing: {
			title: "Tidak ada Kepala Keluarga",
			refused:
				"Pilih siapa Kepala Keluarga di kolom Hubungan. Kalau orangnya belum ada di daftar, tambahkan.",
			family: true,
		},
		head_twice: {
			title: "Kepala Keluarga lebih dari satu",
			refused:
				"Ubah kolom Hubungan sampai tinggal satu Kepala Keluarga. Kalau ini dua keluarga, hapus yang bukan anggota kartu ini, lalu ketik keluarganya sendiri.",
			family: true,
		},
		two_places: {
			title: "Satu nomor KK di dua tempat",
			refused:
				"Lihat di kartu keluarganya RT mana yang benar. Pilih RT itu setelah menekan Ketik.",
			family: true,
		},
		rt_unknown: {
			title: "RT belum ada di Wilayah",
			refused:
				"Tambahkan RT-nya di Wilayah, lalu tekan Periksa lagi. Kalau berkasnya yang salah, tekan Ketik dan pilih RT yang benar.",
			family: true,
		},
		rt_inactive: {
			title: "RT nonaktif di Wilayah",
			refused:
				"Aktifkan lagi RT-nya di Wilayah, lalu tekan Periksa lagi. Kalau keluarganya sudah pindah, tekan Ketik dan pilih RT-nya sekarang.",
			family: true,
		},
		hamlet_unknown: {
			title: `Nama ${hamlet} tidak dikenal`,
			refused: `Pilih ${hamlet} yang dimaksud di Cocokkan, lalu tekan Periksa lagi. Kalau berkas tidak menyebutnya, tekan Ketik dan pilih RT-nya.`,
			family: true,
		},
		hamlet_needed: {
			title: `Berkas ini tidak menyebut ${hamlet}`,
			refused: `Pilih ${hamlet}nya di Cocokkan, lalu tekan Periksa lagi. Atau tekan Ketik dan pilih RT-nya.`,
			inForm: `Pilih RT tempat keluarga ini tinggal.`,
			family: true,
		},
		name_missing: {
			title: "Ada orang tanpa nama",
			refused:
				"Isi namanya dari kartu keluarga. Kalau ini bukan keluarga, misalnya baris jumlah, lewati saja.",
		},
		sex_unknown: {
			title: "Jenis kelamin kosong atau tidak dikenal",
			refused: "Isi kolom L/P dari kartu keluarganya.",
		},
		relationship_unknown: {
			title: "Hubungan keluarga kosong atau tidak dikenal",
			refused:
				"Pilih arti katanya di Cocokkan, lalu tekan Periksa lagi. Atau tekan Ketik dan isi kolom Hubungan.",
		},
		too_many_members: {
			title: "Lebih dari 40 orang dalam satu keluarga",
			refused:
				"Hapus yang bukan anggota kartu ini, lalu simpan. Ketik mereka di keluarganya sendiri.",
			family: true,
		},
		nik_recorded: {
			title: "NIK sudah tercatat di keluarga lain",
			refused:
				"Lihat kartu keluarga yang berlaku. Hapus orang itu dari keluarga ini, atau betulkan NIK-nya.",
		},
		head_recorded: {
			title: "Mungkin keluarga ini sudah tercatat",
			refused:
				"Sudah ada Kepala Keluarga dengan nama yang sama di desa ini, mungkin di RT lain. Cari dulu namanya di menu Keluarga atau Penduduk. Kalau orangnya sama, lewati saja. Kalau orangnya lain, lengkapi lalu simpan.",
		},
		person_twice: {
			title: "Satu orang ada di dua kartu keluarga",
			refused:
				"Misalnya anak yang sudah menikah tetapi masih ada di kartu orang tuanya. Hapus orang itu dari salah satu keluarga, lalu simpan keduanya.",
		},
		family_twice: {
			title: "Keluarga yang sama ada dua kali di berkas",
			refused:
				"Ketik dan simpan satu saja, yang kartu keluarganya masih berlaku. Lewati yang lain.",
			family: true,
		},
		nik_digits: {
			title: "NIK bukan 16 angka",
			noted: NIK_EMPTY,
			inForm: CORRECT_NIK,
		},
		nik_twice: {
			title: "NIK dipakai dua orang yang berbeda",
			noted:
				"NIK keduanya dikosongkan, karena berkas tidak menunjukkan itu NIK siapa. Isi dari kartu keluarganya.",
			inForm:
				"NIK-nya dikosongkan, karena berkas tidak menunjukkan itu NIK siapa. Isi dari kartu keluarganya.",
		},
		nik_is_card_number: {
			title: "NIK berisi nomor KK",
			noted: NIK_EMPTY,
			inForm: NIK_EMPTY,
		},
		card_number_digits: {
			title: "Nomor KK bukan 16 angka",
			noted: "Nomor KK-nya dikosongkan. Isi dari kartu keluarganya.",
			family: true,
			inForm:
				"Betulkan nomor KK-nya dari kartu keluarga, atau kosongkan kalau belum tahu.",
		},
		nik_temporary: {
			title: "NIK sementara (berawalan 0)",
			noted: NIK_EMPTY,
			inForm: NIK_EMPTY,
		},
		card_number_temporary: {
			title: "Nomor KK sementara (berawalan 0)",
			noted: "Nomor KK-nya dikosongkan. Isi dari kartu keluarganya.",
			inForm: "Nomor KK-nya dikosongkan. Isi dari kartu keluarganya.",
			family: true,
		},
		birth_date_unreadable: {
			title: "Tanggal lahir tidak ada di kalender",
			noted: DATE_EMPTY,
			inForm: CORRECT_DATE,
		},
		birth_date_future: {
			title: "Tanggal lahir melewati hari ini",
			noted: DATE_EMPTY,
			inForm: CORRECT_DATE,
		},
		birth_date_missing: {
			title: "Tanggal lahir kosong di berkas",
			noted:
				"Isi dari kartu keluarganya, karena harus ada sebelum data awal dikunci.",
			inForm: "Isi tanggal lahirnya dari kartu keluarga.",
		},
		cell_unreadable: {
			title: "Ada isian yang rusak di berkas",
			noted: LEFT_EMPTY,
			inForm: LEFT_EMPTY,
		},
		number_in_text: {
			title: "NIK atau nomor KK tertulis di isian lain",
			refused:
				"Hapus angka itu kalau tertulis di nama. Di tempat lain, isiannya sudah dikosongkan.",
			noted: LEFT_EMPTY,
		},
		text_too_long: {
			title: "Isian terlalu panjang",
			refused:
				"Tulis namanya lebih pendek. Isian lain yang terlalu panjang sudah dikosongkan.",
			noted: LEFT_EMPTY,
		},
		nik_birth_date: {
			title: "Tanggal lahir tidak cocok dengan NIK",
			noted: AS_IN_FILE,
			inForm: COMPARE,
		},
		nik_sex: {
			title: "Jenis kelamin tidak cocok dengan NIK",
			noted: AS_IN_FILE,
			inForm: COMPARE,
		},
		same_person_maybe: {
			title: "Mungkin orang ini tercatat dua kali",
			noted:
				"Ada orang lain dengan nama dan tanggal lahir yang sama, dan salah satunya tidak punya NIK. Kalau orangnya sama, hapus dari salah satu keluarga.",
			inForm:
				"Ada orang lain dengan nama dan tanggal lahir yang sama, dan salah satunya tidak punya NIK. Kalau orangnya sama, hapus dari keluarga yang bukan tempatnya.",
		},
		row_repeated: {
			title: "Orang yang sama tertulis dua kali di satu keluarga",
			noted: "Dicatat satu kali saja.",
			inForm: "Di sini orangnya hanya ada satu kali.",
		},
		hamlet_differs: {
			title: `Nama ${hamlet} tidak cocok dengan RW-nya`,
			noted:
				"Dicatat di RT dan RW yang tertulis di berkas. Periksa apakah RW-nya benar.",
			family: true,
			inForm: "Periksa di kartu keluarganya apakah RT dan RW ini benar.",
		},
		not_living_here: {
			title: "Menurut berkas sudah tidak tinggal di desa",
			noted:
				"Statusnya di berkas bukan Hidup, misalnya sudah meninggal atau pindah, jadi tidak diambil. Kalau orangnya masih tinggal di desa, tambahkan di keluarganya.",
		},
		citizenship_assumed: {
			title: "Semua orang dianggap WNI",
			noted:
				"Berkas ini tidak memuat kewarganegaraan, jadi semua orang dicatat sebagai WNI. Kalau ada warga negara asing, ubah di data keluarganya.",
		},
	};
}

export const LAYOUT_LABELS: Readonly<Record<ImportLayout, string>> = {
	prodeskel: "Prodeskel",
	open_sid: "OpenSID",
	siak: "SIAK",
};

/** What a list of words is called on the family card. */
export function wordListLabel(list: WordList, term: string): string {
	const labels: Record<WordList, string> = {
		hamlet: term,
		relationship: "Hubungan",
		religion: "Agama",
		education: "Pendidikan",
		occupation: "Pekerjaan",
		marital_status: "Status perkawinan",
		citizenship: "Kewarganegaraan",
	};
	return labels[list];
}
