// The demo seed's content (D-56): every text, name and figure run.ts writes
// through the admin API, as typed constants. The Village's identity comes from
// the bundled region dataset through its code; everything else here is
// invented: the people, the news, the budget and the scores. The photos are
// CC0 (photos/SOURCES.md).
import type {
	AmountsInput,
	DocumentType,
	LatLng,
	NewEdition,
	NewImportantContact,
	NewInstitution,
	NewLandmark,
	NewQuickLink,
	OfficeContact,
	OfficeHours,
	PageMenu,
	RpjmdesPeriod,
	SocialLink,
	TenureKind,
	VillageFacts,
} from "../../src/api/generated/model";

// Desa Sidomukti, Kecamatan Pangkalan Kuras, Kabupaten Pelalawan, Riau.
export const VILLAGE_CODE = "14.05.03.2017";
export const HAMLET_TERM = "Dusun";

export const PHOTOS = {
	sungai: "sungai.jpg",
	sawah: "sawah.jpg",
	jalanDesa: "jalan-desa.jpg",
	kebunSawit: "kebun-sawit.jpg",
	permukiman: "permukiman.jpg",
	kebunKaret: "kebun-karet.jpg",
	jembatan: "jembatan.jpg",
	sawahHijau: "sawah-hijau.jpg",
} as const;
export type Photo = keyof typeof PHOTOS;

export const LOGOS = {
	desa: "desa.jpg",
	koperasi: "koperasi.jpg",
	bumdes: "bumdes.jpg",
	poktan: "poktan.jpg",
} as const;
export type Logo = keyof typeof LOGOS;

// The Village's zone: Pelalawan is in WIB (UTC+7). Dates that must stay
// current (Announcements, Events, APBDes, Indeks Desa, the RPJMDes period) are
// counted from the day the seed runs. Tenures are history and stay fixed.
const VILLAGE_ZONE = "Asia/Jakarta";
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
	return new Date(Date.UTC(year, month - 1, day + days))
		.toISOString()
		.slice(0, 10);
}

// The year of `now`'s day in the Village's zone.
function yearOf(now: Date): number {
	return Number(dayFrom(now, 0).slice(0, 4));
}

// An instant in the Village's zone: the day `days` from `now`, at `time` (HH:MM).
export function stampFrom(now: Date, days: number, time: string): string {
	return `${dayFrom(now, days)}T${time}:00${VILLAGE_OFFSET}`;
}

// A ProseMirror document of plain paragraphs.
export function doc(paragraphs: readonly string[]) {
	return {
		type: "doc",
		content: paragraphs.map((text) => ({
			type: "paragraph",
			content: [{ type: "text", text }],
		})),
	};
}

export const SETTINGS: {
	primaryColour: string;
	office: OfficeContact;
	officeHours: OfficeHours[];
	socialLinks: SocialLink[];
} = {
	primaryColour: "#1f5f3a",
	office: {
		address: "Jalan Poros Desa Nomor 1, Dusun Makmur",
		postal_code: "28382",
		phone: "0761000017",
		whatsapp: "081200002017",
		email: "kantor@desa-demo.example",
	},
	// ISO weekdays: Monday to Thursday 08:00-15:00, Friday 08:00-11:30.
	officeHours: [
		{ day: 1, opens: "08:00", closes: "15:00" },
		{ day: 2, opens: "08:00", closes: "15:00" },
		{ day: 3, opens: "08:00", closes: "15:00" },
		{ day: 4, opens: "08:00", closes: "15:00" },
		{ day: 5, opens: "08:00", closes: "11:30" },
	],
	socialLinks: [
		{ kind: "facebook", url: "https://www.facebook.com/desa.demo.pranata" },
		{ kind: "instagram", url: "https://www.instagram.com/desa.demo.pranata" },
	],
};

export const PROFILE: {
	vision: string;
	missions: string[];
	overview: string[];
} = {
	vision:
		"Terwujudnya desa yang maju, mandiri dan sejahtera berlandaskan gotong royong.",
	missions: [
		"Meningkatkan mutu pelayanan administrasi yang cepat, ramah dan terbuka.",
		"Membangun jalan, jembatan dan saluran air yang menghubungkan kebun dan permukiman.",
		"Mengembangkan usaha tani, kebun rakyat dan BUMDes untuk menambah pendapatan warga.",
		"Menjaga kerukunan warga serta kelestarian sungai dan hutan desa.",
	],
	overview: [
		"Desa ini berada di tengah hamparan kebun sawit dan karet rakyat, dengan sawah tadah hujan di sepanjang aliran sungai kecil.",
		"Sebagian besar warga bekerja sebagai pekebun dan petani; sebagian lain berdagang dan bekerja di BUMDes.",
	],
};

// The period that is three years in on the day the seed runs.
export function rpjmdesPeriod(now: Date): RpjmdesPeriod {
	const year = yearOf(now);
	return { start: year - 3, end: year + 3 };
}

// Four Hamlets; RW numbers run across the Village and RT numbers too.
export const REGION: {
	name: string;
	rws: { number: number; rts: number[] }[];
}[] = [
	{
		name: "Makmur",
		rws: [
			{ number: 1, rts: [1, 2] },
			{ number: 2, rts: [3, 4] },
		],
	},
	{
		name: "Rukun Tani",
		rws: [
			{ number: 3, rts: [5, 6] },
			{ number: 4, rts: [7, 8] },
		],
	},
	{
		name: "Sido Rejo",
		rws: [
			{ number: 5, rts: [9, 10] },
			{ number: 6, rts: [11, 12] },
		],
	},
	{
		name: "Karya Bakti",
		rws: [
			{ number: 7, rts: [13, 14] },
			{ number: 8, rts: [15, 16] },
		],
	},
];

// Invented residents (seed/residents.ts), spread over every RT above; the first
// RT counts as checked on paper, so that Data awal shows both states.
export const DEMO_FAMILIES = 60;

type HeadTenure = {
	name: string;
	kind: TenureKind;
	decree: string;
	startsOn: string;
	endsOn: string | null;
};

// The village head's Tenures, oldest first: two past heads, a Pj. between
// them and the current head, so /pemerintahan lists three past heads.
export const VILLAGE_HEADS: HeadTenure[] = [
	{
		name: "Suparno",
		kind: "definitive",
		decree: "141/KPTS/2007",
		startsOn: "2007-05-14",
		endsOn: "2013-05-13",
	},
	{
		name: "Bambang Riyadi",
		kind: "definitive",
		decree: "141/KPTS/2013",
		startsOn: "2013-06-03",
		endsOn: "2019-06-02",
	},
	{
		name: "Rahmat Hidayat",
		kind: "appointee",
		decree: "141/KPTS/2019/PJ",
		startsOn: "2019-06-03",
		endsOn: "2019-12-15",
	},
	{
		name: "Joko Santoso",
		kind: "definitive",
		decree: "141/KPTS/2019",
		startsOn: "2019-12-16",
		endsOn: null,
	},
];

// The other Positions and who holds them now.
export const STAFF: {
	position: string;
	name: string;
	decree: string;
	startsOn: string;
}[] = [
	{
		position: "Sekretaris Desa",
		name: "Wahyu Kurniawan",
		decree: "141/KPTS/2020/01",
		startsOn: "2020-02-03",
	},
	{
		position: "Kaur Keuangan",
		name: "Siti Aminah",
		decree: "141/KPTS/2020/02",
		startsOn: "2020-02-03",
	},
	{
		position: "Kaur Umum dan Perencanaan",
		name: "Dedi Saputra",
		decree: "141/KPTS/2021/01",
		startsOn: "2021-03-01",
	},
	{
		position: "Kasi Pemerintahan",
		name: "Eko Prasetyo",
		decree: "141/KPTS/2020/03",
		startsOn: "2020-02-03",
	},
	{
		position: "Kasi Kesejahteraan dan Pelayanan",
		name: "Nur Hasanah",
		decree: "141/KPTS/2022/01",
		startsOn: "2022-07-01",
	},
];

// One head per Hamlet, in REGION's order.
export const HAMLET_HEADS: {
	name: string;
	decree: string;
	startsOn: string;
}[] = [
	{ name: "Sugiyanto", decree: "141/KPTS/2020/11", startsOn: "2020-03-02" },
	{ name: "Ahmad Fauzi", decree: "141/KPTS/2020/12", startsOn: "2020-03-02" },
	{ name: "Sri Lestari", decree: "141/KPTS/2023/13", startsOn: "2023-01-09" },
	{ name: "Paiman", decree: "141/KPTS/2020/14", startsOn: "2020-03-02" },
];

export const INSTITUTIONS: NewInstitution[] = [
	{
		name: "Badan Permusyawaratan Desa",
		abbreviation: "BPD",
		description:
			"Membahas dan menyepakati peraturan desa bersama kepala desa, menampung aspirasi warga, dan mengawasi kinerja pemerintah desa.",
		members: [
			{ name: "Haryanto", role: "Ketua" },
			{ name: "Marlina", role: "Wakil Ketua" },
			{ name: "Teguh Wibisono", role: "Sekretaris" },
			{ name: "Yusuf Maulana", role: "Anggota" },
			{ name: "Ratna Dewi", role: "Anggota" },
		],
	},
	{
		name: "Lembaga Pemberdayaan Masyarakat Desa",
		abbreviation: "LPMD",
		description:
			"Menyusun rencana pembangunan bersama warga dan menggerakkan swadaya gotong royong.",
		members: [
			{ name: "Sukardi", role: "Ketua" },
			{ name: "Andi Wijaya", role: "Sekretaris" },
			{ name: "Lilis Suryani", role: "Bendahara" },
		],
	},
	{
		name: "Tim Penggerak PKK",
		abbreviation: "PKK",
		description:
			"Menggerakkan kegiatan kesejahteraan keluarga, posyandu dan pekarangan pangan lestari.",
		members: [
			{ name: "Endang Susilowati", role: "Ketua" },
			{ name: "Wartini", role: "Sekretaris" },
			{ name: "Puji Rahayu", role: "Bendahara" },
		],
	},
	{
		name: "Karang Taruna",
		abbreviation: null,
		description:
			"Wadah kegiatan pemuda desa: olahraga, kesenian dan pelatihan usaha.",
		members: [
			{ name: "Rizky Ramadhan", role: "Ketua" },
			{ name: "Dimas Anggara", role: "Sekretaris" },
		],
	},
];

// Two IDM Editions and two Indeks Desa Editions. IDM ended in 2023 and the API
// derives the scale from the year, so its years are fixed; the Indeks Desa ones
// are last year's and this year's.
export function indeksDesa(now: Date): NewEdition[] {
	const year = yearOf(now);
	return [
		{
			year: 2022,
			score_units: 6874,
			status: "developing",
			dimensions: [
				{ dimension: "social_resilience", score_units: 7429 },
				{ dimension: "economic_resilience", score_units: 6167 },
				{ dimension: "environmental_resilience", score_units: 7026 },
			],
		},
		{
			year: 2023,
			score_units: 7158,
			status: "advanced",
			dimensions: [
				{ dimension: "social_resilience", score_units: 7714 },
				{ dimension: "economic_resilience", score_units: 6500 },
				{ dimension: "environmental_resilience", score_units: 7260 },
			],
		},
		{
			year: year - 1,
			score_units: 6512,
			status: "developing",
			dimensions: [
				{ dimension: "basic_services", score_units: 7020 },
				{ dimension: "social", score_units: 6840 },
				{ dimension: "economy", score_units: 5930 },
				{ dimension: "environment", score_units: 6410 },
				{ dimension: "accessibility", score_units: 6150 },
				{ dimension: "governance", score_units: 6720 },
			],
		},
		{
			year,
			score_units: 6893,
			status: "developing",
			dimensions: [
				{ dimension: "basic_services", score_units: 7310 },
				{ dimension: "social", score_units: 7050 },
				{ dimension: "economy", score_units: 6280 },
				{ dimension: "environment", score_units: 6730 },
				{ dimension: "accessibility", score_units: 6600 },
				{ dimension: "governance", score_units: 7390 },
			],
		},
	];
}

// Inside e2e/fixtures/boundary-polygon.geojson, the boundary the seed uploads.
export const MAP: {
	office: LatLng;
	facts: VillageFacts;
	landmarks: NewLandmark[];
} = {
	office: { latitude: -0.4512, longitude: 101.6487 },
	facts: {
		area_m2: 21_600_000,
		elevation_m: 24,
		district_office_distance_m: 9_800,
		borders: {
			north: "Hutan produksi terbatas",
			east: "Desa tetangga di timur",
			south: "Aliran sungai kecil",
			west: "Kebun sawit rakyat",
		},
	},
	landmarks: [
		{
			name: "SD Negeri 017",
			category: "education",
			latitude: -0.4475,
			longitude: 101.6431,
		},
		{
			name: "Masjid Nurul Huda",
			category: "worship",
			latitude: -0.4538,
			longitude: 101.6512,
		},
		{
			name: "Puskesmas Pembantu",
			category: "health",
			latitude: -0.4496,
			longitude: 101.6526,
		},
		{
			name: "Pasar Desa",
			category: "market",
			latitude: -0.4561,
			longitude: 101.6459,
		},
		{
			name: "Lapangan Sepak Bola",
			category: "sport",
			latitude: -0.4427,
			longitude: 101.6558,
		},
	],
};

export const CATEGORIES = {
	farming: "Pertanian",
	government: "Pemerintahan",
	health: "Kesehatan",
	community: "Kegiatan Warga",
} as const;
export type Category = keyof typeof CATEGORIES;

type Post = {
	title: string;
	paragraphs: string[];
	category: Category | null;
	cover: Photo | null;
	coverCaption?: string;
};

// Published News Posts, newest first.
export const NEWS: Post[] = [
	{
		title: "Musyawarah desa sepakati perbaikan jalan kebun",
		paragraphs: [
			"Warga, BPD dan pemerintah desa bermusyawarah di balai desa untuk menetapkan kegiatan prioritas tahun depan.",
			"Perbaikan jalan kebun sepanjang tiga kilometer menjadi usulan dengan suara terbanyak.",
		],
		category: "government",
		cover: "jalanDesa",
		coverCaption: "Jalan poros yang menghubungkan kebun warga",
	},
	{
		title: "Panen padi sawah tadah hujan lebih awal",
		paragraphs: [
			"Kelompok tani memanen padi dua pekan lebih awal berkat benih unggul dari dinas pertanian.",
		],
		category: "farming",
		cover: "sawah",
	},
	{
		title: "Posyandu balita dan lansia kini setiap pekan",
		paragraphs: [
			"Posyandu di setiap dusun kini buka setiap pekan, bergiliran antara balita dan lansia.",
		],
		category: "health",
		cover: null,
	},
	{
		title: "Peremajaan kebun karet rakyat dimulai",
		paragraphs: [
			"Sebanyak empat puluh pekebun mendapat bibit karet klon unggul untuk meremajakan kebun tua.",
		],
		category: "farming",
		cover: "kebunKaret",
	},
	{
		title: "Gotong royong bersihkan sungai menjelang musim hujan",
		paragraphs: [
			"Warga dari empat dusun membersihkan sampah dan ranting di sepanjang aliran sungai.",
		],
		category: "community",
		cover: "sungai",
	},
	{
		title: "Jembatan penghubung dusun selesai dicat ulang",
		paragraphs: [
			"Pengecatan ulang jembatan dikerjakan secara swadaya oleh pemuda Karang Taruna.",
		],
		category: "community",
		cover: "jembatan",
	},
];

// Published first, so it is the oldest, then given a new Slug (D-25).
export const MOVED_NEWS = {
	title: "Jadwal pelayanan kantor desa selama libur akhir tahun",
	paragraphs: [
		"Kantor desa tetap melayani surat pengantar pada hari kerja di sela libur bersama.",
	],
	cover: "permukiman" as Photo,
	newSlug: "jadwal-pelayanan-libur-akhir-tahun",
};

// Waiting for a publisher.
export const SUBMITTED_NEWS = {
	title: "Pelatihan pembuatan pupuk organik dari pelepah sawit",
	paragraphs: [
		"Kelompok tani akan belajar mengolah pelepah sawit menjadi pupuk organik.",
	],
};

export const DRAFT_NEWS = {
	title: "Rencana lomba kebersihan antardusun",
	paragraphs: ["Naskah ini masih berupa draf."],
};

export const ANNOUNCEMENTS = {
	current: {
		title: "Pembayaran PBB tahun ini dibuka di kantor desa",
		paragraphs: [
			"Warga dapat membayar Pajak Bumi dan Bangunan di kantor desa pada jam pelayanan.",
		],
		startsIn: -3,
		endsIn: 30,
	},
	ended: {
		title: "Pendaftaran pelatihan menjahit sudah ditutup",
		paragraphs: ["Terima kasih kepada seluruh pendaftar."],
		startsIn: -40,
		endsIn: -10,
	},
};

type Agenda = {
	title: string;
	location: string;
	paragraphs: string[];
	category: Category;
	inDays: number;
	from: string;
	to: string;
};

export const EVENTS: {
	upcoming: Agenda;
	cancelled: Agenda & { note: string };
	past: Agenda;
} = {
	upcoming: {
		title: "Rapat koordinasi kegiatan gotong royong",
		location: "Balai Desa",
		paragraphs: ["Seluruh kepala dusun dan ketua RT diharapkan hadir."],
		category: "government",
		inDays: 6,
		from: "09:00",
		to: "11:30",
	},
	cancelled: {
		title: "Pasar murah menjelang akhir tahun",
		location: "Lapangan Sepak Bola",
		paragraphs: ["Pasar murah menyediakan beras, minyak goreng dan gula."],
		category: "community",
		inDays: 12,
		from: "08:00",
		to: "12:00",
		note: "Ditunda sampai pemberitahuan berikutnya.",
	},
	past: {
		title: "Penyuluhan kesehatan keluarga",
		location: "Puskesmas Pembantu",
		paragraphs: ["Penyuluhan dibawakan oleh bidan desa."],
		category: "health",
		inDays: -9,
		from: "09:00",
		to: "12:00",
	},
};

// One Page under each menu.
export const PAGES: { menu: PageMenu; title: string; paragraphs: string[] }[] =
	[
		{
			menu: "profile",
			title: "Sejarah Desa",
			paragraphs: [
				"Desa ini dibuka oleh keluarga perintis yang datang membuka lahan pertanian dan kebun.",
				"Seiring waktu, permukiman tumbuh menjadi empat dusun dan membentuk pemerintahan desa sendiri.",
			],
		},
		{
			menu: "government",
			title: "Tugas Perangkat Desa",
			paragraphs: [
				"Sekretaris desa memimpin sekretariat; kepala urusan dan kepala seksi membantu kepala desa sesuai bidangnya.",
				"Kepala dusun membantu kepala desa di wilayah dusunnya masing-masing.",
			],
		},
		{
			menu: "village_data",
			title: "Potensi Desa",
			paragraphs: [
				"Kebun sawit dan karet rakyat menjadi sumber penghasilan utama warga.",
				"Sawah tadah hujan, kolam ikan dan usaha kecil di sekitar pasar desa terus berkembang.",
			],
		},
		{
			menu: "information",
			title: "Layanan Surat Pengantar",
			paragraphs: [
				"Warga dapat mengurus surat pengantar di kantor desa pada jam pelayanan.",
				"Bawa kartu keluarga dan KTP asli beserta fotokopinya.",
			],
		},
	];

export const ALBUMS: {
	title: string;
	description: string;
	heldIn: number;
	photos: { photo: Photo; caption: string }[];
}[] = [
	{
		title: "Bentang alam desa",
		description: "Sungai, sawah dan jalan yang menghubungkan dusun-dusun.",
		heldIn: -20,
		photos: [
			{ photo: "sungai", caption: "Sungai pada sore hari" },
			{ photo: "sawah", caption: "Sawah menjelang panen" },
			{ photo: "sawahHijau", caption: "Padi yang baru tumbuh" },
			{ photo: "jembatan", caption: "Jembatan penghubung dusun" },
		],
	},
	{
		title: "Kebun dan permukiman",
		description: "Kebun rakyat dan jalan permukiman warga.",
		heldIn: -45,
		photos: [
			{ photo: "kebunSawit", caption: "Jalan setapak di kebun sawit" },
			{ photo: "kebunKaret", caption: "Kebun karet rakyat" },
			{ photo: "jalanDesa", caption: "Jalan poros desa" },
			{ photo: "permukiman", caption: "Jalan permukiman" },
		],
	},
];

type Contact = Omit<NewImportantContact, "contact_category_id">;

export const CONTACTS: { category: string; items: Contact[] }[] = [
	{
		category: "Darurat",
		items: [
			{
				title: "Panggilan darurat",
				phone: "112",
				description: "Nomor darurat nasional.",
			},
			{ title: "Pemadam kebakaran", phone: "113", description: null },
		],
	},
	{
		category: "Kesehatan",
		items: [
			{
				title: "Bidan Desa",
				phone: "081200002101",
				description: "Melayani persalinan dan pemeriksaan ibu hamil.",
			},
			{
				title: "Ambulans Desa",
				phone: "081200002102",
				description: "Siaga setiap hari.",
			},
		],
	},
	{
		category: "Pemerintahan",
		items: [
			{
				title: "Kantor Desa",
				phone: "0761000017",
				description: "Senin sampai Jumat pada jam pelayanan.",
			},
			{ title: "Bhabinkamtibmas", phone: "081200002103", description: null },
		],
	},
];

// All use e2e/fixtures/doc.pdf as their file.
export function documents(now: Date): {
	title: string;
	description: string;
	type: DocumentType;
	fiscalYear: number;
}[] {
	const year = yearOf(now);
	const period = rpjmdesPeriod(now);
	return [
		{
			title: `Peraturan Desa tentang RPJMDes ${period.start}-${period.end}`,
			description: "Rencana pembangunan jangka menengah desa.",
			type: "rpjmdes",
			fiscalYear: period.start,
		},
		{
			title: `Laporan Realisasi APBDes ${year - 1}`,
			description: `Realisasi pendapatan dan belanja sampai 31 Desember ${year - 1}.`,
			type: "realisation_report",
			fiscalYear: year - 1,
		},
		{
			title: `APBDes ${year}`,
			description: `Anggaran pendapatan dan belanja desa tahun ${year}.`,
			type: "apbdes",
			fiscalYear: year,
		},
		{
			title: `APBDes Perubahan ${year}`,
			description: `Perubahan anggaran tahun ${year}.`,
			type: "apbdes_amendment",
			fiscalYear: year,
		},
	];
}

function amounts(
	income: AmountsInput["income"],
	spending: AmountsInput["spending"],
	financing: AmountsInput["financing"],
): AmountsInput {
	return { income, spending, financing };
}

// Two fiscal years, last year and this year, each with both Semester
// realisations (cumulative: up to 30 June, then up to 31 December); this year
// also has an amendment, the newest version, so /apbdes shows "Versi Perubahan"
// and Semester II.
export function apbdes(now: Date): {
	year: number;
	versions: { adoptedOn: string; amounts: AmountsInput }[];
	realisations: { semester: 1 | 2; amounts: AmountsInput }[];
}[] {
	const year = yearOf(now);
	// 14 August, or yesterday while that is still to come.
	const august = `${year}-08-14`;
	const yesterday = dayFrom(now, -1);
	const amendedOn = yesterday < august ? yesterday : august;
	return [
		{
			year: year - 1,
			versions: [
				{
					adoptedOn: `${year - 2}-12-20`,
					amounts: amounts(
						{
							pad: 45_000_000,
							dana_desa: 1_020_000_000,
							tax_share: 38_000_000,
							add: 610_000_000,
							province_aid: 100_000_000,
							regency_aid: 50_000_000,
							other: 5_000_000,
						},
						{
							governance: 640_000_000,
							development: 820_000_000,
							community: 120_000_000,
							empowerment: 230_000_000,
							emergency: 80_000_000,
						},
						{ receipts: 22_000_000, expenditures: 0 },
					),
				},
			],
			realisations: [
				{
					semester: 1,
					amounts: amounts(
						{
							pad: 19_500_000,
							dana_desa: 612_000_000,
							tax_share: 15_200_000,
							add: 280_000_000,
							province_aid: 0,
							regency_aid: 25_000_000,
							other: 1_800_000,
						},
						{
							governance: 291_000_000,
							development: 348_500_000,
							community: 47_000_000,
							empowerment: 94_000_000,
							emergency: 18_000_000,
						},
						{ receipts: 22_000_000, expenditures: 0 },
					),
				},
				{
					semester: 2,
					amounts: amounts(
						{
							pad: 43_750_000,
							dana_desa: 1_020_000_000,
							tax_share: 36_400_000,
							add: 610_000_000,
							province_aid: 100_000_000,
							regency_aid: 50_000_000,
							other: 4_600_000,
						},
						{
							governance: 628_300_000,
							development: 806_000_000,
							community: 116_500_000,
							empowerment: 224_000_000,
							emergency: 61_000_000,
						},
						{ receipts: 22_000_000, expenditures: 0 },
					),
				},
			],
		},
		{
			year,
			versions: [
				{
					adoptedOn: `${year - 1}-12-22`,
					amounts: amounts(
						{
							pad: 48_000_000,
							dana_desa: 1_050_000_000,
							tax_share: 40_000_000,
							add: 640_000_000,
							province_aid: 100_000_000,
							regency_aid: 60_000_000,
							other: 5_000_000,
						},
						{
							governance: 660_000_000,
							development: 850_000_000,
							community: 125_000_000,
							empowerment: 240_000_000,
							emergency: 70_000_000,
						},
						{ receipts: 52_000_000, expenditures: 0 },
					),
				},
				{
					adoptedOn: amendedOn,
					amounts: amounts(
						{
							pad: 48_000_000,
							dana_desa: 1_050_000_000,
							tax_share: 40_000_000,
							add: 640_000_000,
							province_aid: 150_000_000,
							regency_aid: 60_000_000,
							other: 5_000_000,
						},
						{
							governance: 660_000_000,
							development: 900_000_000,
							community: 125_000_000,
							empowerment: 240_000_000,
							emergency: 70_000_000,
						},
						{ receipts: 52_000_000, expenditures: 0 },
					),
				},
			],
			realisations: [
				{
					semester: 1,
					amounts: amounts(
						{
							pad: 21_000_000,
							dana_desa: 630_000_000,
							tax_share: 16_500_000,
							add: 300_000_000,
							province_aid: 0,
							regency_aid: 30_000_000,
							other: 2_000_000,
						},
						{
							governance: 305_000_000,
							development: 362_000_000,
							community: 51_000_000,
							empowerment: 99_000_000,
							emergency: 15_000_000,
						},
						{ receipts: 52_000_000, expenditures: 0 },
					),
				},
				{
					semester: 2,
					amounts: amounts(
						{
							pad: 46_200_000,
							dana_desa: 1_050_000_000,
							tax_share: 38_900_000,
							add: 640_000_000,
							province_aid: 150_000_000,
							regency_aid: 60_000_000,
							other: 4_300_000,
						},
						{
							governance: 648_500_000,
							development: 884_000_000,
							community: 121_000_000,
							empowerment: 233_500_000,
							emergency: 52_000_000,
						},
						{ receipts: 52_000_000, expenditures: 0 },
					),
				},
			],
		},
	];
}

export const PARTNERS: { name: string; url: string | null; logo: Logo }[] = [
	{ name: "BUMDes Mukti Sejahtera", url: null, logo: "bumdes" },
	{
		name: "KUD Sumber Rezeki",
		url: "https://kud-demo.example",
		logo: "koperasi",
	},
	{ name: "Kelompok Tani Rukun Makmur", url: null, logo: "poktan" },
];

export const QUICK_LINKS: NewQuickLink[] = [
	{ label: "APBDes", target: "/apbdes" },
	{ label: "Agenda", target: "/agenda" },
	{ label: "Pemerintahan", target: "/pemerintahan" },
	{ label: "Kontak", target: "/kontak" },
];

export const HERO = {
	photo: "sawah" as Photo,
	heading: "Desa yang tumbuh bersama warganya",
	lead: "Kabar, layanan, anggaran dan data desa dalam satu tempat.",
	buttonLabel: "Kenali desa",
	buttonTarget: "/profil",
};

export const WELCOME = {
	paragraphs: [
		"Assalamualaikum warahmatullahi wabarakatuh. Selamat datang di situs desa kami.",
		"Melalui situs ini, warga dapat mengikuti kabar, agenda, dan penggunaan anggaran desa.\nSemoga bermanfaat bagi kita semua.",
	],
};
