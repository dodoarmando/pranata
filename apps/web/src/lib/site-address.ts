// The public site's own pages, by the names the menu gives them.
export const SITE_PAGES = [
	{ address: "/profil", label: "Profil desa" },
	{ address: "/profil#visi-misi", label: "Visi dan misi" },
	{ address: "/wilayah", label: "Wilayah dan peta" },
	{ address: "/pemerintahan", label: "Pemerintahan" },
	{ address: "/apbdes", label: "APBDes" },
	{ address: "/indeks-desa", label: "Indeks Desa" },
	{ address: "/berita", label: "Berita" },
	{ address: "/pengumuman", label: "Pengumuman" },
	{ address: "/agenda", label: "Agenda kegiatan" },
	{ address: "/galeri", label: "Galeri" },
	{ address: "/dokumen", label: "Dokumen" },
	{ address: "/kontak", label: "Kontak penting" },
] as const;

/**
 * An address as the API wants it: a whole one on this site becomes the part
 * after the site's name; anything else stays as it was typed.
 */
export function toSiteAddress(typed: string, origin: string): string {
	if (!typed.startsWith(`${origin}/`)) return typed;
	return typed.slice(origin.length);
}
