import {
	BedIcon,
	BookOpenTextIcon,
	Building2Icon,
	CalendarDaysIcon,
	CalendarRangeIcon,
	ChartColumnIncreasingIcon,
	ClipboardListIcon,
	ContactIcon,
	FilesIcon,
	FileTextIcon,
	FolderOpenIcon,
	HandshakeIcon,
	HistoryIcon,
	IdCardIcon,
	IdCardLanyardIcon,
	ImagesIcon,
	LandmarkIcon,
	LayoutTemplateIcon,
	LinkIcon,
	type LucideIcon,
	MailIcon,
	MapPinnedIcon,
	MegaphoneIcon,
	MessageSquareQuoteIcon,
	NetworkIcon,
	NewspaperIcon,
	NotebookPenIcon,
	PanelTopIcon,
	PhoneIcon,
	PrinterIcon,
	SettingsIcon,
	SlidersHorizontalIcon,
	SquarePenIcon,
	UserCogIcon,
	UserSearchIcon,
	UsersIcon,
	WalletIcon,
} from "lucide-react";
import type { Permission, ResidentData } from "@/api/generated/model";

// The routes the menu and the "new" buttons lead to.
export type AdminPath =
	| "/admin/desa/profil"
	| "/admin/desa/wilayah"
	| "/admin/desa/peta"
	| "/admin/desa/perangkat"
	| "/admin/desa/lembaga"
	| "/admin/desa/indeks-desa"
	| "/admin/desa/pengaturan"
	| "/admin/kependudukan/data-awal"
	| "/admin/kependudukan/penduduk"
	| "/admin/kependudukan/keluarga"
	| "/admin/kependudukan/peristiwa"
	| "/admin/kependudukan/sementara"
	| "/admin/kependudukan/rekap"
	| "/admin/kependudukan/cetak"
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

interface Screen {
	label: string;
	icon: LucideIcon;
	// The page of the public site this screen feeds, for "Lihat situs".
	site?: string;
}

export interface NavItem extends Screen {
	to: AdminPath;
	// An array means any of them.
	permission: Permission | Permission[] | null;
	// Only there before the Baseline is locked, or only after it (D-61).
	baseline?: "open" | "locked";
}

// Planned (R2+) and not rendered, so the menu never links to a dead page.
interface PlannedItem {
	label: string;
	to: null;
}

export interface NavGroup {
	label: string;
	icon: LucideIcon;
	items: (NavItem | PlannedItem)[];
	// About residents: gone while the Installation holds none (D-65).
	residents?: true;
}

const planned = (...labels: string[]): PlannedItem[] =>
	labels.map((label) => ({ label, to: null }));

const CONTENT: Permission[] = ["content.write", "content.publish"];

// What staff open most often comes first: writing for the site, then what the
// village sets once. Surat belongs to R3. The groups fold,
// one open at a time, and minimised the menu shows nothing but their icons, so
// each has one of its own.
export const NAV: NavGroup[] = [
	{
		label: "Konten situs",
		icon: SquarePenIcon,
		items: [
			{
				label: "Berita",
				icon: NewspaperIcon,
				to: "/admin/situs/berita",
				site: "/berita",
				permission: CONTENT,
			},
			{
				label: "Pengumuman",
				icon: MegaphoneIcon,
				to: "/admin/situs/pengumuman",
				site: "/pengumuman",
				permission: CONTENT,
			},
			{
				label: "Agenda",
				icon: CalendarDaysIcon,
				to: "/admin/situs/agenda",
				site: "/agenda",
				permission: CONTENT,
			},
			{
				label: "Galeri",
				icon: ImagesIcon,
				to: "/admin/situs/galeri",
				site: "/galeri",
				permission: CONTENT,
			},
			{
				label: "Halaman",
				icon: FileTextIcon,
				to: "/admin/situs/halaman",
				permission: CONTENT,
			},
		],
	},
	{
		label: "Halaman depan",
		icon: LayoutTemplateIcon,
		items: [
			{
				label: "Foto pembuka",
				icon: PanelTopIcon,
				to: "/admin/situs/hero",
				site: "/",
				permission: "content.publish",
			},
			{
				label: "Sambutan Kepala Desa",
				icon: MessageSquareQuoteIcon,
				to: "/admin/situs/sambutan",
				site: "/pemerintahan",
				permission: "content.publish",
			},
			{
				label: "Tautan cepat",
				icon: LinkIcon,
				to: "/admin/situs/tautan-cepat",
				site: "/",
				permission: "content.publish",
			},
			{
				label: "Mitra",
				icon: HandshakeIcon,
				to: "/admin/situs/mitra",
				site: "/",
				permission: "content.publish",
			},
		],
	},
	{
		label: "Informasi publik",
		icon: FolderOpenIcon,
		items: [
			{
				label: "Dokumen transparansi",
				icon: FilesIcon,
				to: "/admin/situs/dokumen",
				site: "/dokumen",
				permission: CONTENT,
			},
			{
				label: "Ringkasan APBDes",
				icon: WalletIcon,
				to: "/admin/situs/apbdes",
				site: "/apbdes",
				permission: "budget.manage",
			},
			{
				label: "Kontak penting",
				icon: PhoneIcon,
				to: "/admin/situs/kontak",
				site: "/kontak",
				permission: CONTENT,
			},
		],
	},
	{
		label: "Desa",
		icon: LandmarkIcon,
		items: [
			{
				label: "Profil desa",
				icon: BookOpenTextIcon,
				to: "/admin/desa/profil",
				site: "/profil",
				permission: "village.manage",
			},
			{
				label: "Wilayah",
				icon: NetworkIcon,
				to: "/admin/desa/wilayah",
				site: "/wilayah",
				permission: "village.manage",
			},
			{
				label: "Peta",
				icon: MapPinnedIcon,
				to: "/admin/desa/peta",
				site: "/wilayah",
				permission: "village.manage",
			},
			{
				label: "Perangkat desa",
				icon: IdCardLanyardIcon,
				to: "/admin/desa/perangkat",
				site: "/pemerintahan",
				permission: "village.manage",
			},
			{
				label: "Lembaga desa",
				icon: Building2Icon,
				to: "/admin/desa/lembaga",
				site: "/pemerintahan",
				permission: "village.manage",
			},
			{
				label: "Indeks Desa",
				icon: ChartColumnIncreasingIcon,
				to: "/admin/desa/indeks-desa",
				site: "/indeks-desa",
				permission: "village.manage",
			},
			{
				label: "Pengaturan desa",
				icon: SlidersHorizontalIcon,
				to: "/admin/desa/pengaturan",
				site: "/",
				permission: "village.manage",
			},
		],
	},
	{
		label: "Kependudukan",
		icon: ContactIcon,
		residents: true,
		items: [
			{
				label: "Data awal",
				icon: ClipboardListIcon,
				to: "/admin/kependudukan/data-awal",
				permission: "resident.read",
				baseline: "open",
			},
			{
				label: "Penduduk",
				icon: UserSearchIcon,
				to: "/admin/kependudukan/penduduk",
				permission: "resident.read",
			},
			{
				label: "Keluarga",
				icon: IdCardIcon,
				to: "/admin/kependudukan/keluarga",
				permission: "resident.read",
			},
			{
				label: "Peristiwa",
				icon: NotebookPenIcon,
				to: "/admin/kependudukan/peristiwa",
				permission: "resident.read",
				baseline: "locked",
			},
			{
				label: "Penduduk sementara",
				icon: BedIcon,
				to: "/admin/kependudukan/sementara",
				permission: "resident.read",
			},
			{
				label: "Rekap bulanan",
				icon: CalendarRangeIcon,
				to: "/admin/kependudukan/rekap",
				permission: "resident.read",
				baseline: "locked",
			},
			{
				label: "Cetak buku dan daftar",
				icon: PrinterIcon,
				to: "/admin/kependudukan/cetak",
				permission: "resident.read",
			},
		],
	},
	{
		label: "Surat",
		icon: MailIcon,
		items: planned(
			"Surat layanan",
			"Surat tercatat",
			"Buku agenda surat keluar",
			"Jenis surat",
			"Penomoran",
		),
	},
	{
		label: "Sistem",
		icon: SettingsIcon,
		items: [
			{
				label: "Pengguna",
				icon: UsersIcon,
				to: "/admin/sistem/pengguna",
				permission: "user.manage",
			},
			{
				label: "Peran",
				icon: UserCogIcon,
				to: "/admin/sistem/peran",
				permission: "role.manage",
			},
			{
				label: "Log audit",
				icon: HistoryIcon,
				to: "/admin/sistem/log-audit",
				permission: "audit.read",
			},
		],
	},
];

const ICONS = new Map(
	NAV.flatMap((group) => group.items).flatMap((item) =>
		item.to === null ? [] : [[item.to, item.icon] as const],
	),
);

// The icon a screen has in the menu, so a link to it elsewhere can carry it.
export function iconOf(to: AdminPath): LucideIcon {
	return ICONS.get(to) ?? FileTextIcon;
}

export interface VisibleItem extends Screen {
	to: AdminPath;
}

export interface VisibleGroup {
	label: string;
	icon: LucideIcon;
	items: VisibleItem[];
}

function allowed(
	permission: NavItem["permission"],
	held: readonly Permission[],
): boolean {
	if (!permission) return true;
	return [permission].flat().some((one) => held.includes(one));
}

// Items the User lacks the Permission for are dropped, and so are groups left
// with no enabled item. While `residentData` is off, so is every group about
// residents, and `populationLocked` decides between the items of before and
// after the lock.
export function visibleNav(
	permissions: readonly Permission[],
	residentData: ResidentData,
	populationLocked: boolean,
	groups: NavGroup[] = NAV,
): VisibleGroup[] {
	return groups.flatMap((group) => {
		if (group.residents && residentData === "off") return [];
		const items = group.items.flatMap((item) => {
			if (item.to === null || !allowed(item.permission, permissions)) return [];
			if (item.baseline && (item.baseline === "locked") !== populationLocked) {
				return [];
			}
			const { permission: _, baseline: __, ...visible } = item;
			return [visible];
		});
		return items.length > 0
			? [{ label: group.label, icon: group.icon, items }]
			: [];
	});
}

export interface Place {
	group: string;
	item: VisibleItem;
	// A screen under the item's own, such as the editor of one News Post.
	inside: boolean;
}

// Whether an address is an item's own or lies under it.
export function leadsTo(item: VisibleItem, pathname: string): boolean {
	return pathname === item.to || pathname.startsWith(`${item.to}/`);
}

// Where an address sits in the menu, or null for the home screen and for one
// the menu does not lead to.
export function placeOf(
	groups: VisibleGroup[],
	pathname: string,
): Place | null {
	for (const group of groups) {
		for (const item of group.items) {
			if (leadsTo(item, pathname)) {
				return { group: group.label, item, inside: pathname !== item.to };
			}
		}
	}
	return null;
}
