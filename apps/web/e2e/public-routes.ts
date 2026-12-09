import { SEED } from "./seed/site-seed";
import { siteSeed } from "./stack";

export type PublicRoute = {
	path: string;
	heading: string | RegExp;
	// Body text that must be in the server-rendered HTML (D-11).
	text?: string;
};

// Every public route the smoke spec gates. Each public-site task appends its
// routes here, so a new page cannot skip the budget, axe or no-JS checks.
export function publicRoutes(): PublicRoute[] {
	const seed = siteSeed();
	return [
		{ path: "/", heading: SEED.hero.heading },
		{ path: "/berita", heading: "Berita desa", text: SEED.news[0]?.title },
		{
			path: `/berita/${seed.newsSlug}`,
			heading: SEED.news[0]?.title ?? "",
			text: SEED.news[0]?.paragraphs[0],
		},
		{
			path: `/berita/${seed.newsNoCoverSlug}`,
			heading: SEED.news[1]?.title ?? "",
			text: SEED.news[1]?.paragraphs[0],
		},
		{
			path: "/pengumuman",
			heading: "Pengumuman",
			text: SEED.announcements.current.title,
		},
		{
			path: `/pengumuman/${seed.announcementSlug}`,
			heading: SEED.announcements.current.title,
			text: SEED.announcements.current.paragraphs[0],
		},
		{
			path: "/agenda",
			heading: "Agenda kegiatan",
			text: SEED.events.upcoming.title,
		},
		{
			path: "/agenda?waktu=lalu",
			heading: "Agenda kegiatan",
			text: SEED.events.past.title,
		},
		{
			path: `/agenda/${seed.eventSlug}`,
			heading: SEED.events.upcoming.title,
			text: SEED.events.upcoming.paragraphs[0],
		},
		{
			path: `/agenda/${seed.cancelledEventSlug}`,
			heading: SEED.events.cancelled.title,
			text: SEED.events.cancelled.note,
		},
		{ path: "/profil", heading: "Profil Desa", text: "Riwayat Indeks Desa" },
		{ path: "/wilayah", heading: "Wilayah & Peta", text: SEED.map.hamlets[0] },
		{
			path: "/pemerintahan",
			heading: "Pemerintahan desa",
			text: SEED.government.secretary.name,
		},
		{ path: "/indeks-desa", heading: "Indeks Desa", text: "Berkembang" },
		{
			path: `/halaman/${seed.pageSlugs.history}`,
			heading: SEED.pages.history.title,
			text: SEED.pages.history.paragraphs[0],
		},
		{
			path: `/halaman/${seed.pageSlugs.information}`,
			heading: SEED.pages.information.title,
			text: SEED.pages.information.paragraphs[0],
		},
		{
			path: "/apbdes",
			heading: /^APBDes Tahun \d{4}$/,
			text: "Pembiayaan netto",
		},
		{ path: "/dokumen", heading: "Dokumen", text: SEED.document.title },
		{
			path: "/kontak",
			heading: "Kontak penting",
			text: SEED.contacts.items[0]?.title,
		},
		{
			path: "/cari?q=musyawarah",
			heading: "Hasil pencarian",
			text: SEED.news[0]?.paragraphs[0],
		},
		{ path: "/galeri", heading: "Galeri", text: SEED.album.title },
		{
			path: `/galeri/${seed.albumSlug}`,
			heading: SEED.album.title,
			text: SEED.album.description,
		},
	];
}
