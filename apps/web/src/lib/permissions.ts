import type { Permission, SessionInfo } from "@/api/generated/model";

export const PERMISSION_LABELS: Record<Permission, string> = {
	"village.manage": "Mengelola data desa",
	"content.write": "Menulis konten",
	"content.publish": "Menerbitkan konten",
	"budget.manage": "Mengelola APBDes",
	"audit.read": "Melihat log audit",
	"user.manage": "Mengelola pengguna",
	"role.manage": "Mengelola peran",
};

// What each lets a User do, in a sentence, for whoever builds a Role.
export const PERMISSION_HINTS: Record<Permission, string> = {
	"village.manage":
		"Profil, wilayah, peta, perangkat, lembaga, dan pengaturan desa.",
	"content.write": "Menulis berita dan lainnya, lalu mengajukannya.",
	"content.publish":
		"Menerbitkan, mengubah yang sudah terbit, dan mengatur halaman depan.",
	"budget.manage": "Mengisi APBDes dan realisasinya.",
	"audit.read": "Melihat siapa mengubah apa dan kapan.",
	"user.manage": "Menambah pengguna dan membuat tautan akses.",
	"role.manage": "Membuat peran dan memilih hak aksesnya.",
};

export const PERMISSION_GROUPS: { label: string; permissions: Permission[] }[] =
	[
		{ label: "Desa", permissions: ["village.manage"] },
		{
			label: "Situs web",
			permissions: ["content.write", "content.publish", "budget.manage"],
		},
		{
			label: "Sistem",
			permissions: ["audit.read", "user.manage", "role.manage"],
		},
	];

export function can(
	session: SessionInfo | null,
	permission: Permission,
): boolean {
	return session?.user.permissions.includes(permission) ?? false;
}
