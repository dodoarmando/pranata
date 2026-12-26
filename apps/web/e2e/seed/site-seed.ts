// The public site's seed content: every title and text the specs assert, in
// synthetic Indonesian with no real village names (D-02). run.ts writes it
// through the admin API; specs import SEED to assert against it and read the
// slugs the API assigned from target/e2e/site-seed.json (siteSeed() in
// ../stack.ts).

type Node = Record<string, unknown>;
export type Doc = { type: "doc"; content: Node[] };

export function paragraph(text: string): Node {
	return { type: "paragraph", content: [{ type: "text", text }] };
}

export function youtube(videoId: string): Node {
	return { type: "youtube", attrs: { videoId } };
}

export function doc(...blocks: (string | Node)[]): Doc {
	return {
		type: "doc",
		content: blocks.map((block) =>
			typeof block === "string" ? paragraph(block) : block,
		),
	};
}

// The Village's zone: the e2e village is in Riau, which is WIB (UTC+7).
export const VILLAGE_ZONE = "Asia/Jakarta";
const VILLAGE_OFFSET = "+07:00";

// A calendar day in the Village's zone, `YYYY-MM-DD`, `days` from `now`'s day.
export function dayFrom(now: Date, days: number): string {
	const today = new Intl.DateTimeFormat("en-CA", {
		timeZone: VILLAGE_ZONE,
		year: "numeric",
		month: "2-digit",
		day: "2-digit",
	}).format(now);
	const [year, month, day] = today.split("-").map(Number) as [
		number,
		number,
		number,
	];
	const shifted = new Date(Date.UTC(year, month - 1, day + days));
	return shifted.toISOString().slice(0, 10);
}

// An instant in the Village's zone: the day `days` from `now`, at `time` (HH:MM).
export function stampFrom(now: Date, days: number, time: string): string {
	return `${dayFrom(now, days)}T${time}:00${VILLAGE_OFFSET}`;
}

export const SEED = {
	settings: {
		primaryColour: "#7a2e0e",
		office: {
			address: "Jalan Mawar Nomor 12, Dusun Satu",
			email: "kantor@desa.example",
			phone: "0761555012",
			postal_code: "28381",
			whatsapp: "081200000012",
		},
		// ISO weekdays: Monday to Thursday 08:00-15:00, Friday 08:00-11:00.
		officeHours: [
			{ day: 1, opens: "08:00", closes: "15:00" },
			{ day: 2, opens: "08:00", closes: "15:00" },
			{ day: 3, opens: "08:00", closes: "15:00" },
			{ day: 4, opens: "08:00", closes: "15:00" },
			{ day: 5, opens: "08:00", closes: "11:00" },
		],
		facebook: "https://www.facebook.com/desacontohbenih",
	},
	profile: {
		vision: "Desa mandiri, rukun dan sejahtera bagi seluruh warga.",
		missions: [
			"Meningkatkan pelayanan publik yang cepat dan terbuka.",
			"Mendorong usaha tani dan ekonomi warga.",
			"Menjaga kerukunan dan kelestarian lingkungan.",
		],
		rpjmdes: { start: 2022, end: 2027 },
		overview: "Ringkasan desa dari benih situs.",
	},
	government: {
		head: {
			name: "Slamet Wibowo",
			decree: "141/KEP/2022",
			startsOn: "2022-03-01",
		},
		formerHead: {
			name: "Hendra Gunawan",
			decree: "141/KEP/2016",
			startsOn: "2016-03-01",
			endsOn: "2022-02-28",
		},
		secretary: {
			name: "Rina Marlina",
			position: "Sekretaris Desa",
			decree: "142/KEP/2023",
			startsOn: "2023-01-02",
			// An acting holder: the cards read "Plt.".
			kind: "acting",
		},
		institution: {
			name: "Badan Permusyawaratan Desa",
			abbreviation: "BPD",
			description:
				"Lembaga perwakilan warga yang mengawasi jalannya pemerintahan desa.",
			members: [
				{ name: "Agus Prasetyo", role: "Ketua" },
				{ name: "Sri Wahyuni", role: "Anggota" },
			],
		},
	},
	indeksDesa: {
		idm: {
			year: 2023,
			score_units: 7312,
			status: "advanced",
			dimensions: [
				{ dimension: "social_resilience", score_units: 7800 },
				{ dimension: "economic_resilience", score_units: 6900 },
				{ dimension: "environmental_resilience", score_units: 7236 },
			],
		},
		indeksDesa: {
			year: 2024,
			score_units: 6420,
			status: "developing",
			dimensions: [
				{ dimension: "basic_services", score_units: 6800 },
				{ dimension: "social", score_units: 6500 },
				{ dimension: "economy", score_units: 6100 },
				{ dimension: "environment", score_units: 6300 },
				{ dimension: "accessibility", score_units: 6400 },
				{ dimension: "governance", score_units: 6420 },
			],
		},
	},
	map: {
		hamlets: ["Cempaka", "Melati"],
		// The one RW and its RTs, under the first Hamlet, where the invented
		// residents live. No spec and no import fixture takes the number 100.
		rw: { number: 100, rts: [1, 2] },
		office: { latitude: -0.45, longitude: 101.65 },
		facts: {
			area_m2: 18_400_000,
			elevation_m: 12,
			district_office_distance_m: 14_500,
			borders: {
				north: "Desa Contoh Utara",
				east: "Sungai Contoh",
				south: "Desa Contoh Selatan",
				west: "Kebun Karet Warga",
			},
		},
		landmarks: [
			{
				name: "SD Negeri 1 Contoh",
				category: "education",
				latitude: -0.46,
				longitude: 101.64,
			},
			{
				name: "Masjid Al-Hidayah",
				category: "worship",
				latitude: -0.44,
				longitude: 101.66,
			},
		],
	},
	// Invented Families (seed/residents.ts) in the RTs above.
	families: 6,
	category: "Pertanian",
	youtubeVideoId: "M7lc1UVf-VE",
	// Eleven published posts, newest first. [0] has a cover and a YouTube
	// embed, [1] has no cover, [2] is in "Pertanian"; the others have a cover.
	news: [
		{
			title: "Musyawarah desa tetapkan kegiatan prioritas & anggaran",
			paragraphs: [
				"Warga dan perangkat desa bermusyawarah menetapkan kegiatan prioritas tahun ini.",
				"Rekaman rapat dapat disaksikan pada video berikut.",
			],
			coverCaption: "Suasana musyawarah desa di balai pertemuan",
		},
		{
			title: "Posyandu balita buka layanan tambahan setiap pekan",
			paragraphs: ["Layanan penimbangan balita kini tersedia setiap pekan."],
		},
		{
			title: "Kelompok tani mulai musim tanam padi gogo",
			paragraphs: ["Kelompok tani membagikan benih untuk musim tanam ini."],
			category: true,
		},
		{
			title: "Gotong royong bersihkan saluran air dusun",
			paragraphs: ["Warga membersihkan saluran air menjelang musim hujan."],
		},
		{
			title: "Pelatihan kerajinan anyaman untuk ibu rumah tangga",
			paragraphs: ["Pelatihan anyaman diikuti dua puluh peserta."],
		},
		{
			title: "Lomba kebersihan antar dusun dimulai",
			paragraphs: ["Penilaian lomba dilakukan setiap akhir bulan."],
		},
		{
			title: "Perbaikan jalan usaha tani rampung",
			paragraphs: [
				"Jalan usaha tani sepanjang dua kilometer selesai diperbaiki.",
			],
		},
		{
			title: "Penyaluran bantuan pangan tahap kedua",
			paragraphs: ["Bantuan pangan disalurkan kepada keluarga yang berhak."],
		},
		{
			title: "Pembentukan tim siaga bencana desa",
			paragraphs: ["Tim siaga bencana beranggotakan dua belas relawan."],
		},
		{
			title: "Senam sehat bersama setiap Minggu pagi",
			paragraphs: ["Senam sehat berlangsung di lapangan desa."],
		},
		{
			title: "Pendataan penerima manfaat telah dibuka",
			paragraphs: ["Pendataan dilakukan oleh petugas dusun."],
		},
	],
	draftNews: {
		title: "Rencana kegiatan yang belum diumumkan",
		paragraphs: ["Naskah ini masih berupa draf."],
	},
	// Published first (so the oldest), then given a new Slug on purpose (D-25).
	movedNews: {
		title: "Jadwal pelayanan kantor desa selama masa libur",
		paragraphs: ["Pelayanan kantor desa mengikuti jadwal libur bersama."],
		newSlug: "jadwal-layanan-kantor-desa-libur",
	},
	announcements: {
		current: {
			title: "Pembayaran pajak bumi dan bangunan dibuka",
			paragraphs: [
				"Pembayaran dapat dilakukan di kantor desa pada jam pelayanan.",
			],
		},
		ended: {
			title: "Pendaftaran kelas pelatihan menjahit",
			paragraphs: ["Pendaftaran sudah ditutup."],
			newSlug: "pelatihan-menjahit-ditutup",
		},
	},
	events: {
		upcoming: {
			title: "Rapat koordinasi kegiatan gotong royong",
			location: "Balai Desa",
			paragraphs: ["Seluruh ketua dusun diharapkan hadir."],
		},
		cancelled: {
			title: "Pasar murah menjelang hari raya",
			location: "Lapangan Desa",
			paragraphs: ["Pasar murah menyediakan kebutuhan pokok."],
			note: "Ditunda karena cuaca buruk.",
		},
		past: {
			title: "Penyuluhan kesehatan keluarga",
			location: "Posyandu Dusun Dua",
			paragraphs: ["Penyuluhan dibawakan oleh petugas puskesmas."],
		},
	},
	pages: {
		history: {
			title: "Sejarah Desa",
			paragraphs: [
				"Desa ini dibuka oleh para perintis yang datang membuka lahan pertanian.",
				"Seiring waktu, dusun-dusun tumbuh dan membentuk pemerintahan desa.",
			],
		},
		information: {
			title: "Layanan Kependudukan",
			paragraphs: [
				"Warga dapat mengurus surat pengantar di kantor desa.",
				"Bawa kartu keluarga asli dan fotokopinya.",
			],
		},
	},
	album: {
		title: "Kegiatan gotong royong",
		description: "Foto kegiatan kerja bakti warga.",
		photoCount: 3,
		captions: ["Membersihkan saluran", "Memperbaiki jalan", "Makan bersama"],
	},
	contacts: {
		category: "Darurat",
		items: [
			{
				title: "Ambulans Desa",
				phone: "081200000101",
				description: "Siaga setiap hari.",
			},
			{
				title: "Petugas Siaga Bencana",
				phone: "081200000102",
				description: "Hubungi saat terjadi bencana.",
			},
		],
	},
	document: {
		title: "APBDes 2026",
		description: "Dokumen APBDes tahun anggaran 2026.",
		type: "apbdes",
		fiscalYear: 2026,
	},
	// Shares the first document's PDF: both must show, each once.
	sharedDocument: {
		title: "Rencana Kerja Pemerintah Desa 2026",
		description: "Dokumen RKPDes tahun 2026, memakai berkas yang sama.",
		type: "rkpdes",
		fiscalYear: 2026,
	},
	apbdes: {
		year: 2026,
		adoptedOn: "2026-01-10",
		amounts: {
			income: {
				pad: 50_000_000,
				dana_desa: 900_000_000,
				tax_share: 120_000_000,
				add: 650_000_000,
				province_aid: 80_000_000,
				regency_aid: 150_000_000,
				other: 20_000_000,
			},
			spending: {
				governance: 700_000_000,
				development: 800_000_000,
				community: 150_000_000,
				empowerment: 250_000_000,
				emergency: 70_000_000,
			},
			financing: { receipts: 0, expenditures: 0 },
		},
		// Semester I: what has been collected and spent up to 30 June.
		realisation: {
			income: {
				pad: 20_000_000,
				dana_desa: 540_000_000,
				tax_share: 60_000_000,
				add: 390_000_000,
				province_aid: 40_000_000,
				regency_aid: 75_000_000,
				other: 8_000_000,
			},
			spending: {
				governance: 380_000_000,
				development: 410_000_000,
				community: 70_000_000,
				empowerment: 120_000_000,
				emergency: 30_000_000,
			},
			financing: { receipts: 0, expenditures: 0 },
		},
	},
	partners: [
		{ name: "Koperasi Tani Makmur", url: "https://koperasi.example" },
		{ name: "BUMDes Tirta Jaya", url: null },
	],
	quickLinks: [
		{ label: "APBDes", target: "/apbdes" },
		{ label: "Agenda", target: "/agenda" },
	],
	hero: {
		heading: "Desa yang terbuka untuk warganya",
		lead: "Kabar, layanan dan data desa dalam satu tempat.",
	},
	welcome: {
		paragraphs: [
			"Assalamualaikum warahmatullahi wabarakatuh, selamat datang di situs desa kami.",
			"Situs ini kami buka agar warga mudah mengikuti kegiatan desa.\nSemoga bermanfaat bagi kita semua.",
		],
	},
};
