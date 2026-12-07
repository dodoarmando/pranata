import {
	FileTextIcon,
	GlobeIcon,
	LandmarkIcon,
	type LucideIcon,
	ShieldIcon,
	UsersIcon,
} from "lucide-react";
import type { Permission } from "@/api/generated/model";

// Routes that exist today. An item with `to: null` is planned (R1+) and is not
// rendered, so the menu never links to a dead page.
export type AdminPath =
	| "/admin/desa/profil"
	| "/admin/desa/wilayah"
	| "/admin/desa/peta"
	| "/admin/desa/perangkat"
	| "/admin/desa/lembaga"
	| "/admin/desa/indeks-desa"
	| "/admin/desa/pengaturan"
	| "/admin/situs/hero"
	| "/admin/situs/sambutan"
	| "/admin/situs/berita"
	| "/admin/situs/berita/baru"
	| "/admin/situs/pengumuman"
	| "/admin/situs/pengumuman/baru"
	| "/admin/situs/agenda"
	| "/admin/situs/agenda/baru"
	| "/admin/situs/halaman"
	| "/admin/situs/halaman/baru"
	| "/admin/situs/galeri"
	| "/admin/situs/galeri/baru"
	| "/admin/situs/kontak"
	| "/admin/situs/mitra"
	| "/admin/situs/tautan-cepat"
	| "/admin/situs/dokumen"
	| "/admin/situs/apbdes"
	| "/admin/sistem/pengguna"
	| "/admin/sistem/peran"
	| "/admin/sistem/log-audit";

export interface NavItem {
	label: string;
	to: AdminPath | null;
	// An array means any of them.
	permission: Permission | Permission[] | null;
}

export interface NavGroup {
	label: string;
	icon: LucideIcon;
	items: NavItem[];
}

// Structure follows the admin prototype. Kependudukan and Surat belong to R2/R3.
export const NAV: NavGroup[] = [
	{
		label: "Desa",
		icon: LandmarkIcon,
		items: [
			{
				label: "Profil desa",
				to: "/admin/desa/profil",
				permission: "village.manage",
			},
			{
				label: "Wilayah",
				to: "/admin/desa/wilayah",
				permission: "village.manage",
			},
			{
				label: "Peta",
				to: "/admin/desa/peta",
				permission: "village.manage",
			},
			{
				label: "Perangkat desa",
				to: "/admin/desa/perangkat",
				permission: "village.manage",
			},
			{
				label: "Lembaga desa",
				to: "/admin/desa/lembaga",
				permission: "village.manage",
			},
			{
				label: "Indeks Desa",
				to: "/admin/desa/indeks-desa",
				permission: "village.manage",
			},
			{
				label: "Pengaturan desa",
				to: "/admin/desa/pengaturan",
				permission: "village.manage",
			},
		],
	},
	{
		label: "Kependudukan",
		icon: UsersIcon,
		items: [
			{ label: "Penduduk", to: null, permission: null },
			{ label: "Keluarga", to: null, permission: null },
			{ label: "Peristiwa", to: null, permission: null },
			{ label: "Rekap bulanan", to: null, permission: null },
			{ label: "Buku induk", to: null, permission: null },
			{ label: "Buku mutasi", to: null, permission: null },
		],
	},
	{
		label: "Surat",
		icon: FileTextIcon,
		items: [
			{ label: "Surat layanan", to: null, permission: null },
			{ label: "Surat tercatat", to: null, permission: null },
			{ label: "Buku agenda surat keluar", to: null, permission: null },
			{ label: "Jenis surat", to: null, permission: null },
			{ label: "Penomoran", to: null, permission: null },
		],
	},
	{
		label: "Situs web",
		icon: GlobeIcon,
		items: [
			{
				label: "Hero beranda",
				to: "/admin/situs/hero",
				permission: "content.publish",
			},
			{
				label: "Sambutan Kepala Desa",
				to: "/admin/situs/sambutan",
				permission: "content.publish",
			},
			{
				label: "Berita",
				to: "/admin/situs/berita",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Pengumuman",
				to: "/admin/situs/pengumuman",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Agenda",
				to: "/admin/situs/agenda",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Halaman",
				to: "/admin/situs/halaman",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Galeri",
				to: "/admin/situs/galeri",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Kontak penting",
				to: "/admin/situs/kontak",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Mitra",
				to: "/admin/situs/mitra",
				permission: "content.publish",
			},
			{
				label: "Tautan cepat",
				to: "/admin/situs/tautan-cepat",
				permission: "content.publish",
			},
			{
				label: "Dokumen transparansi",
				to: "/admin/situs/dokumen",
				permission: ["content.write", "content.publish"],
			},
			{
				label: "Ringkasan APBDes",
				to: "/admin/situs/apbdes",
				permission: "budget.manage",
			},
		],
	},
	{
		label: "Sistem",
		icon: ShieldIcon,
		items: [
			{
				label: "Pengguna",
				to: "/admin/sistem/pengguna",
				permission: "user.manage",
			},
			{
				label: "Peran",
				to: "/admin/sistem/peran",
				permission: "role.manage",
			},
			{
				label: "Log audit",
				to: "/admin/sistem/log-audit",
				permission: "audit.read",
			},
		],
	},
];

export interface VisibleGroup {
	label: string;
	icon: LucideIcon;
	items: { label: string; to: AdminPath }[];
}

function allowed(
	permission: NavItem["permission"],
	held: readonly Permission[],
): boolean {
	if (!permission) return true;
	return [permission].flat().some((one) => held.includes(one));
}

// Items the User lacks the Permission for are dropped, and so are groups left
// with no enabled item.
export function visibleNav(
	permissions: readonly Permission[],
	groups: NavGroup[] = NAV,
): VisibleGroup[] {
	return groups.flatMap((group) => {
		const items = group.items.flatMap((item) =>
			item.to && allowed(item.permission, permissions)
				? [{ label: item.label, to: item.to }]
				: [],
		);
		return items.length > 0
			? [{ label: group.label, icon: group.icon, items }]
			: [];
	});
}
