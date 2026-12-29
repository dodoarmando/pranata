import type { PageMenu, PublicPageLink } from "@/api/public/model";

export type MenuLink = { label: string; hint?: string; to: string };
export type MenuEntry = {
	label: string;
	to?: string;
	children?: MenuLink[];
	// The `parent_menu` of the Pages the group lists.
	menu?: PageMenu;
};

const pageLink = (page: PublicPageLink): MenuLink => ({
	label: page.title,
	to: `/halaman/${page.slug}`,
});

// The public menu: the fixed entries of the prototype, with each Published
// Page appended to its menu group in the order the API lists them. The
// population entry is there only while there are figures to show (D-04, D-89).
export function buildMenu(
	pages: PublicPageLink[],
	hasFigures: boolean,
): MenuEntry[] {
	const under = (menu: PageMenu) =>
		pages.filter((p) => p.parent_menu === menu).map(pageLink);
	const government = under("government");

	return [
		{ label: "Beranda", to: "/" },
		{
			label: "Profil",
			menu: "profile",
			children: [
				{
					label: "Profil Desa",
					hint: "Gambaran umum dan identitas desa",
					to: "/profil",
				},
				{
					label: "Visi & Misi",
					hint: "Arah pembangunan desa",
					to: "/profil#visi-misi",
				},
				{
					label: "Wilayah & Peta",
					hint: "Luas, batas, dan peta wilayah",
					to: "/wilayah",
				},
				...under("profile"),
			],
		},
		government.length > 0
			? {
					label: "Pemerintahan",
					menu: "government",
					children: [
						{ label: "Struktur pemerintahan", to: "/pemerintahan" },
						...government,
					],
				}
			: { label: "Pemerintahan", to: "/pemerintahan" },
		{
			label: "Data Desa",
			menu: "village_data",
			children: [
				{ label: "APBDes", hint: "Anggaran dan realisasinya", to: "/apbdes" },
				{
					label: "Indeks Desa",
					hint: "Status dan skor dari kementerian",
					to: "/indeks-desa",
				},
				...(hasFigures
					? [
							{
								label: "Data Penduduk",
								hint: "Jumlah warga dan keluarga",
								to: "/penduduk",
							},
						]
					: []),
				...under("village_data"),
			],
		},
		{
			label: "Informasi",
			menu: "information",
			children: [
				{ label: "Berita", hint: "Kabar terbaru dari desa", to: "/berita" },
				{
					label: "Pengumuman",
					hint: "Informasi penting untuk warga",
					to: "/pengumuman",
				},
				{ label: "Agenda", hint: "Jadwal kegiatan desa", to: "/agenda" },
				{ label: "Galeri", hint: "Album foto kegiatan", to: "/galeri" },
				...under("information"),
			],
		},
		{ label: "Dokumen", to: "/dokumen" },
		{ label: "Kontak", to: "/kontak" },
	];
}

export type MenuGroup = MenuEntry & { children: MenuLink[] };

// The menu group that lists an address, for a page's breadcrumb and its tabs.
export function groupOf(menu: MenuEntry[], to: string): MenuGroup | undefined {
	return menu.find((entry): entry is MenuGroup =>
		Boolean(entry.children?.some((link) => link.to === to)),
	);
}
