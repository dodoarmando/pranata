const FALLBACK = "Terjadi kesalahan. Coba lagi.";

const LINK_INVALID =
	"Tautan ini sudah tidak berlaku. Minta tautan baru kepada Administrator.";

const UNREADABLE =
	"Permintaan tidak dapat dibaca. Muat ulang halaman lalu coba lagi.";

const TOO_MANY =
	"Terlalu banyak percobaan masuk. Coba lagi dalam beberapa menit.";

// Indonesian copy for every problem+json `code` the API can return.
const MESSAGES: Record<string, string> = {
	invalid_json: UNREADABLE,
	json_required: UNREADABLE,
	invalid_credentials: "Nama pengguna atau kata sandi salah.",
	too_many_attempts: TOO_MANY,
	too_many_requests: TOO_MANY,
	access_link_used: LINK_INVALID,
	access_link_revoked: LINK_INVALID,
	access_link_expired: LINK_INVALID,
	access_link_not_found: LINK_INVALID,
	password_length: "Kata sandi 10–128 karakter.",
	username_invalid:
		"Nama pengguna 3–64 karakter: huruf kecil, angka, titik, garis bawah atau tanda hubung, tanpa spasi. Mis. sri.wahyuni.",
	unsupported_media_type:
		"Format foto tidak didukung. Gunakan JPEG, PNG, atau WebP.",
	file_too_large: "Ukuran berkas melebihi batas.",
	file_not_pdf: "Berkas harus berupa PDF.",
	// Web-only: the API never emits these two.
	upload_timeout: "Unggahan terlalu lama. Periksa sinyal lalu coba lagi.",
	upload_poll_gave_up: "Koneksi terputus saat memproses berkas. Coba lagi.",
	image_too_large: "Resolusi foto terlalu besar.",
	image_truncated: "Berkas foto rusak atau tidak lengkap. Unggah ulang.",
	image_unreadable:
		"Berkas ini bukan foto yang bisa dibaca. Gunakan foto lain.",
	image_undecodable: "Foto tidak dapat diproses. Gunakan foto lain.",
	username_taken: "Nama pengguna sudah dipakai. Pilih yang lain.",
	required: "Isian ini wajib diisi.",
	duplicate: "Isian ini hanya boleh dikirim satu kali.",
	invalid: "Isian tidak valid. Periksa kembali.",
	range_invalid: "Tanggal selesai harus sesudah tanggal mulai.",
	database_unavailable: "Layanan sedang terganggu. Coba lagi sebentar lagi.",
	print_busy: "Cetakan lain sedang disiapkan. Coba lagi sebentar lagi.",
	// Web-only: no answer came, so nothing says whether the save went through.
	connection_lost: "Koneksi terputus. Isian tetap ada, coba lagi.",
	invalid_multipart: "Unggahan tidak dapat dibaca. Coba lagi.",
	file_unreadable: "Berkas ini bukan berkas Excel yang bisa dibaca.",
	file_too_complex:
		"Berkas ini terlalu berat untuk dibaca. Gunakan berkas asli dari aplikasinya, tanpa diubah.",
	import_busy: "Berkas lain sedang dibaca. Coba lagi sebentar lagi.",
	layout_unknown:
		"Susunan berkas ini tidak dikenal. Gunakan berkas asli dari aplikasinya, tanpa diubah.",
	columns_missing:
		"Ada kolom yang hilang di berkas ini. Unduh ulang berkasnya, jangan diubah.",
	number_stored_as_number:
		"NIK atau nomor KK di berkas ini tersimpan sebagai angka, jadi digit terakhirnya sudah hilang. Unduh ulang berkasnya dan jangan simpan ulang di Excel.",
	several_sheets:
		"Berkas ini berisi beberapa lembar data. Minta satu berkas untuk tiap lembar.",
	too_many_rows:
		"Isi berkas ini terlalu banyak. Satu berkas paling banyak 30.000 baris.",
	media_not_found: "Foto tidak ditemukan.",
	stale_write: "Data sudah diubah orang lain. Muat ulang halaman.",
	hero_not_ready: "Foto masih diproses. Tunggu sebentar.",
	overview_invalid: "Ringkasan desa tidak valid. Periksa kembali isiannya.",
	overview_too_large: "Ringkasan desa terlalu besar.",
	validation_failed: "Isian belum benar. Periksa kembali.",
	village_not_initialized: "Data desa belum disiapkan.",
	resident_data_disabled: "Data penduduk tidak diaktifkan di server ini.",
	resident_data_mode_mismatch:
		"Jenis data penduduk di basis data tidak sama dengan pengaturan server. Hubungi pengelola server.",
	population_locked:
		"Data awal sudah dikunci. Penduduk hanya bertambah atau berkurang lewat pencatatan peristiwa.",
	population_not_locked: "Data awal belum dikunci.",
	population_not_published: "Angka penduduk belum ditampilkan di situs desa.",
	baseline_not_ready:
		"Data awal belum dapat dikunci. Lengkapi dulu yang masih kurang.",
	baseline_in_use:
		"Penguncian tidak dapat dibatalkan lagi karena sudah ada perubahan yang dicatat sesudahnya.",
	first_month_invalid: "Bulan pertama harus bulan ini atau bulan depan.",
	month_not_found: "Bulan ini tidak ada dalam rekapitulasi.",
	month_not_ended: "Bulan ini belum berakhir, jadi belum dapat ditutup.",
	earlier_month_not_sent:
		"Laporan bulan sebelumnya belum ditandai terkirim. Selesaikan dulu bulan itu.",
	recap_does_not_add_up:
		"Rekapitulasi tidak cocok dengan data penduduk, jadi bulan ini belum dapat ditutup. Hubungi pengelola server.",
	month_changed:
		"Data bulan ini baru saja berubah. Muat ulang halaman, lalu periksa kembali.",
	month_not_closed: "Bulan ini belum ditutup.",
	month_sent: "Laporan bulan ini sudah terkirim dan tidak dapat diubah lagi.",
	sent_date_invalid:
		"Tanggal kirim harus sesudah bulan itu berakhir dan tidak melewati hari ini.",
	signer_inactive:
		"Masa jabatan penanda tangan yang dipilih sudah berakhir. Pilih pejabat lain.",
	event_date_future: "Tanggal kejadian tidak boleh melewati hari ini.",
	event_date_too_early:
		"Tanggal ini lebih awal dari perubahan yang sudah dicatat. Periksa kembali tanggalnya.",
	new_head_needed:
		"Kepala Keluarga pergi dan masih ada anggota lain. Pilih kepala yang baru.",
	same_rt:
		"Ada keluarga yang sudah berada di RT tujuan. Pilih RT lain atau lepaskan keluarga itu.",
	nik_left:
		"NIK ini milik warga yang pernah pindah keluar. Pastikan dulu bahwa orangnya sama.",
	nik_of_dead:
		"NIK ini milik warga yang tercatat meninggal. Batalkan dulu catatan kematiannya jika itu keliru.",
	members_fixed:
		"Data awal sudah dikunci. Anggota keluarga hanya bertambah atau berkurang lewat pencatatan peristiwa.",
	use_a_move:
		"Data awal sudah dikunci. RT keluarga hanya dapat diganti dengan mencatat pindah RT.",
	birth_date_of_event:
		"Tanggal lahir ini berasal dari catatan kelahiran. Batalkan dulu catatan itu jika tanggalnya keliru.",
	resident_not_active: "Orang ini sudah tercatat meninggal atau pindah.",
	change_not_found: "Catatan perubahan tidak ditemukan.",
	already_voided: "Catatan ini sudah dibatalkan.",
	stay_not_found: "Penduduk sementara tidak ditemukan.",
	stay_ended: "Tanggal pergi orang ini sudah tercatat.",
	left_before_arrival: "Tanggal pergi tidak boleh sebelum tanggal datang.",
	identity_format:
		"Nomor identitas terdiri dari 5 sampai 20 huruf dan angka, tanpa tanda baca.",
	birth_date_or_age:
		"Isi salah satu: tanggal lahir, atau umur jika tanggalnya tidak diketahui.",
	newer_change:
		"Ada catatan yang lebih baru yang bergantung pada catatan ini. Batalkan dulu yang lebih baru.",
	relationships_needed:
		"Keluarga ini harus punya satu Kepala Keluarga. Isi hubungan setiap anggotanya.",
	family_not_found: "Keluarga tidak ditemukan.",
	number_in_text:
		"Jangan tulis NIK atau nomor KK di sini. Isi di kolomnya sendiri.",
	rt_without_families:
		"Belum ada keluarga di RT ini, jadi belum bisa ditandai sudah diperiksa.",
	resident_not_found: "Penduduk tidak ditemukan.",
	resident_elsewhere: "Orang ini sudah tercatat di keluarga lain.",
	card_number_format: "Nomor KK terdiri dari 16 angka.",
	card_number_taken: "Nomor KK ini sudah tercatat di keluarga lain.",
	nik_format: "NIK terdiri dari 16 angka.",
	nik_taken: "NIK ini sudah tercatat di keluarga lain.",
	nik_twice: "NIK ini sudah dipakai anggota lain di keluarga ini.",
	nik_is_card_number: "Ini nomor KK, bukan NIK.",
	// Web-only, up to `birth_date_unreadable`: the forms word or find these
	// themselves.
	date_unreadable:
		"Tanggal ditulis hari-bulan-tahun, mis. 12-03-1980, dan harus ada di kalender.",
	before_birth: "Tanggal ini sebelum tanggal lahir orangnya.",
	born_after_arrival: "Orang ini lahir sesudah tanggal datang.",
	too_many_members: "Satu kartu keluarga memuat paling banyak 40 orang.",
	birth_date_unreadable:
		"Tanggal lahir ditulis hari-bulan-tahun, mis. 12-03-1980, dan harus ada di kalender.",
	birth_date_future: "Tanggal lahir tidak boleh melewati hari ini.",
	age_range: "Umur sampai harus sama dengan atau lebih dari umur mulai.",
	nobody_matches:
		"Tidak ada penduduk yang cocok dengan pencarian dan saringan ini.",
	head_missing: "Keluarga harus punya satu Kepala Keluarga.",
	head_twice: "Keluarga hanya boleh punya satu Kepala Keluarga.",
	head_must_stay:
		"Kepala Keluarga tidak dapat dipindahkan selama masih ada anggota lain. Pilih dulu kepala yang baru.",
	rt_unknown: "RT tidak ditemukan.",
	rt_inactive: "RT ini nonaktif.",
	village_code_format: "Kode desa terdiri dari 10 angka, mis. 14.05.03.2002.",
	village_code_unknown:
		"Kode desa tidak ditemukan dalam data wilayah Kemendagri.",
	region_parent_invalid: "Wilayah ini tidak dapat memiliki bagian di bawahnya.",
	region_parent_inactive: "Wilayah induknya nonaktif. Aktifkan dulu.",
	region_unit_has_active_children: "Nonaktifkan dulu RW atau RT di bawahnya.",
	region_unit_has_families:
		"Masih ada keluarga yang tinggal di RT ini. Pindahkan dulu ke RT lain.",
	region_unit_in_use:
		"Wilayah ini sudah dipakai, jadi hanya dapat dinonaktifkan.",
	region_unit_not_found: "Wilayah tidak ditemukan.",
	region_name_taken: "Nama ini sudah dipakai.",
	region_number_taken: "Nomor ini sudah dipakai.",
	number_invalid: "Nomor harus 1–999.",
	region_levels_in_use:
		"Tingkat RW tidak dapat diubah karena RW atau RT sudah tercatat.",
	order_mismatch: "Urutan tidak lengkap. Muat ulang halaman.",
	position_kind_invalid: "Jenis jabatan tidak valid.",
	hamlet_not_found: "Wilayah tidak ditemukan atau nonaktif.",
	hamlet_has_head_position: "Wilayah ini sudah punya jabatan kepala.",
	position_name_taken: "Nama jabatan sudah dipakai.",
	position_name_derived:
		"Nama jabatan kepala wilayah mengikuti nama wilayahnya.",
	position_builtin: "Jabatan Kepala Desa tidak dapat dinonaktifkan.",
	position_has_active_tenure:
		"Jabatan ini masih dipegang. Akhiri dulu masa jabatannya.",
	official_has_active_tenure:
		"Perangkat desa ini masih menjabat. Akhiri dulu masa jabatannya.",
	photo_not_ready: "Foto masih diproses. Tunggu sebentar.",
	position_not_found: "Jabatan tidak ditemukan.",
	official_not_found: "Perangkat desa tidak ditemukan.",
	institution_not_found: "Lembaga tidak ditemukan.",
	institution_name_taken: "Nama lembaga sudah dipakai.",
	category_name_taken: "Nama kategori sudah dipakai.",
	contact_category_name_taken: "Nama kategori sudah dipakai.",
	category_builtin:
		"Kategori Umum tidak dapat dihapus, tetapi namanya dapat diubah.",
	category_in_use: "Kategori ini masih dipakai, jadi tidak dapat dihapus.",
	contact_category_in_use:
		"Kategori ini masih memiliki kontak, jadi tidak dapat dihapus.",
	category_not_found: "Kategori tidak ditemukan.",
	contact_category_not_found: "Kategori tidak ditemukan.",
	partner_not_found: "Mitra tidak ditemukan.",
	quick_link_not_found: "Tautan tidak ditemukan.",
	link_target_invalid:
		"Pilih halaman dari daftar, atau tulis alamat di situs ini yang diawali /.",
	hero_target_invalid:
		"Tujuan harus alamat di situs ini (diawali /) atau alamat https://.",
	welcome_empty: "Sambutan belum diisi.",
	button_incomplete: "Isi teks tombol dan tujuannya, atau kosongkan keduanya.",
	content_not_found: "Konten tidak ditemukan.",
	content_not_editable:
		"Anda tidak dapat mengubah konten ini. Konten yang sudah terbit atau milik orang lain hanya dapat diubah oleh penerbit.",
	invalid_transition: "Status konten sudah berubah. Muat ulang halaman.",
	title_length: "Belum diisi, atau lebih dari 150 karakter.",
	query_length: "Kata pencarian 2–100 karakter.",
	body_required: "Isi belum ditulis.",
	body_invalid: "Isi tidak valid. Periksa kembali isiannya.",
	body_too_large: "Isi terlalu besar.",
	event_cancelled: "Agenda ini sudah dibatalkan.",
	event_not_cancelled: "Agenda ini tidak sedang dibatalkan.",
	location_length: "Lokasi belum diisi, atau lebih dari 150 karakter.",
	cover_not_ready: "Foto sampul masih diproses. Tunggu sebentar.",
	photo_not_image: "Berkas ini bukan foto.",
	album_empty:
		"Tambahkan minimal satu foto yang sudah selesai diproses sebelum menerbitkan.",
	too_many_photos: "Satu album paling banyak 300 foto.",
	album_photo_not_found: "Foto tidak ditemukan di album ini.",
	slug_invalid:
		"Alamat hanya boleh berisi huruf kecil, angka, dan tanda hubung.",
	slug_taken: "Alamat ini sudah dipakai.",
	slug_not_fixed: "Alamat ditetapkan saat konten pertama kali terbit.",
	year_invalid: "Tahun tidak valid.",
	edition_year_taken: "Edisi tahun ini sudah ada.",
	score_invalid: "Skor di luar rentang skala.",
	dimension_invalid: "Dimensi tidak sesuai dengan skala edisi.",
	edition_not_found: "Edisi tidak ditemukan.",
	amount_not_whole: "Jumlah harus dalam rupiah penuh, tanpa sen.",
	amount_negative: "Jumlah tidak boleh negatif.",
	amount_too_large: "Jumlah terlalu besar.",
	adopted_on_outside_year:
		"Tanggal penetapan harus pada tahun anggaran ini atau tahun sebelumnya.",
	adopted_before_previous:
		"Tanggal penetapan tidak boleh sebelum versi sebelumnya.",
	adopted_after_next: "Tanggal penetapan tidak boleh setelah versi berikutnya.",
	// Web-only: the API never emits this one.
	rupiah_invalid: "Tulis jumlah dalam rupiah penuh, mis. 2.420.000.000.",
	version_not_latest: "Hanya versi terakhir yang dapat dihapus.",
	apbdes_no_version: "Isi APBDes tahun ini dulu sebelum realisasinya.",
	apbdes_version_not_found: "Versi APBDes tidak ditemukan.",
	apbdes_year_not_found: "APBDes tahun ini belum diisi.",
	apbdes_realisation_not_found: "Realisasi APBDes tidak ditemukan.",
	official_linked: "Perangkat desa ini sudah terhubung dengan pengguna lain.",
	position_inactive: "Jabatan ini nonaktif.",
	official_inactive: "Perangkat desa ini nonaktif.",
	date_in_future: "Tanggal tidak boleh melewati hari ini.",
	tenure_overlaps:
		"Masa jabatan ini bertumpuk dengan masa jabatan lain pada jabatan yang sama.",
	tenure_ended: "Masa jabatan ini sudah berakhir.",
	tenure_not_found: "Masa jabatan tidak ditemukan.",
	setup_completed: "Desa sudah disiapkan.",
	hamlet_term_length: "Sebutan wilayah 1–20 karakter.",
	colour_invalid:
		"Kode warna tidak dikenali. Pilih warna di atas, atau tulis kode seperti #006D4B.",
	colour_contrast:
		"Warna terlalu terang: teks putih di atasnya sulit dibaca. Pilih warna yang lebih gelap.",
	postal_code_invalid: "Kode pos terdiri dari 5 angka.",
	phone_invalid: "Nomor telepon tidak valid.",
	email_invalid: "Alamat email tidak valid.",
	text_too_long: "Isian terlalu panjang.",
	too_many_items: "Jumlah butir melebihi batas.",
	period_invalid: "Periode RPJMDes tidak valid.",
	hours_invalid: "Jam pelayanan tidak valid. Periksa jam buka dan tutup.",
	social_url_invalid: "Tempel alamat lengkap halamannya, seperti pada contoh.",
	url_invalid: "Alamat tautan harus diawali https://.",
	outside_indonesia: "Koordinat berada di luar wilayah Indonesia.",
	boundary_invalid:
		"Berkas batas wilayah harus GeoJSON berisi satu Polygon atau MultiPolygon dengan koordinat bujur dan lintang (WGS 84).",
	boundary_too_complex:
		"Batas wilayah terlalu rinci. Sederhanakan dulu, maksimal 50.000 titik.",
	landmark_not_found: "Titik penting tidak ditemukan.",
	logo_not_ready: "Logo masih diproses. Tunggu sebentar.",
	not_found: "Data tidak ditemukan.",
	unauthenticated: "Sesi berakhir. Silakan masuk kembali.",
	csrf_mismatch: "Sesi tidak valid. Muat ulang halaman lalu coba lagi.",
	sudo_required: "Konfirmasi kata sandi Anda untuk melanjutkan.",
	permission_denied: "Anda tidak memiliki hak akses untuk tindakan ini.",
	administrator_only: "Hanya Administrator yang dapat melakukan ini.",
	own_role: "Anda tidak dapat mengubah peran Anda sendiri.",
	permission_not_held:
		"Anda hanya dapat memberikan hak akses yang Anda miliki.",
	stronger_user:
		"Anda tidak dapat mengubah pengguna yang hak aksesnya lebih luas dari Anda.",
	stronger_role:
		"Peran ini memiliki hak akses yang tidak Anda miliki, jadi tidak dapat Anda ubah atau hapus.",
	user_not_found: "Pengguna tidak ditemukan.",
	role_not_found: "Peran tidak ditemukan.",
	role_in_use: "Peran masih dipakai pengguna, jadi tidak dapat dihapus.",
	role_name_taken: "Nama peran sudah dipakai.",
	role_builtin: "Peran Administrator tidak dapat diubah.",
	name_length: "Nama wajib diisi dan tidak boleh melebihi batas panjangnya.",
	last_administrator: "Harus ada minimal satu Administrator aktif.",
	cannot_deactivate_self: "Anda tidak dapat menonaktifkan akun sendiri.",
	user_inactive: "Pengguna ini nonaktif. Aktifkan kembali terlebih dahulu.",
	passkey_failed: "Passkey tidak dapat diverifikasi. Coba lagi.",
	passkey_challenge_expired: "Waktu verifikasi habis. Coba lagi.",
	passkey_not_found: "Passkey tidak ditemukan.",
	passkey_exists: "Passkey ini sudah terdaftar.",
	internal_error: FALLBACK,
};

// The codes that have copy, for the test that compares them with the API.
export const MESSAGE_CODES: readonly string[] = Object.keys(MESSAGES);

export function messageFor(code: string): string {
	return Object.hasOwn(MESSAGES, code)
		? (MESSAGES[code] ?? FALLBACK)
		: FALLBACK;
}
