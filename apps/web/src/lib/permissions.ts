import type {
	Permission,
	ResidentData,
	SessionInfo,
} from "@/api/generated/model";

export const PERMISSION_LABELS: Record<Permission, string> = {
	"village.manage": "Mengelola data desa",
	"content.write": "Menulis konten",
	"content.publish": "Menerbitkan konten",
	"budget.manage": "Mengelola APBDes",
	"resident.read": "Melihat data penduduk",
	"resident.sensitive": "Melihat NIK dan nomor KK",
	"resident.write": "Mengelola data penduduk",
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
	"resident.read":
		"Melihat penduduk dan keluarga; NIK dan nomor KK disamarkan.",
	"resident.sensitive": "Melihat NIK dan nomor KK lengkap serta mencetaknya.",
	"resident.write": "Menambah dan mengubah data penduduk dan keluarga.",
	"audit.read": "Melihat siapa mengubah apa dan kapan.",
	"user.manage": "Menambah pengguna dan membuat tautan akses.",
	"role.manage": "Membuat peran dan memilih hak aksesnya.",
};

// What each includes, as the API closes a Role's set when it saves it (D-67).
const IMPLIED: Partial<Record<Permission, Permission[]>> = {
	"resident.sensitive": ["resident.read"],
	"resident.write": ["resident.read", "resident.sensitive"],
};

/** `permissions` and everything they include. */
export function withImplied(
	permissions: Iterable<Permission>,
): Set<Permission> {
	const all = new Set<Permission>();
	for (const permission of permissions) {
		all.add(permission);
		for (const included of IMPLIED[permission] ?? []) all.add(included);
	}
	return all;
}

/** Whether ticking `permission` is settled by another one in `permissions`. */
export function isIncluded(
	permission: Permission,
	permissions: Iterable<Permission>,
): boolean {
	return [...permissions].some((p) => IMPLIED[p]?.includes(permission));
}

export const PERMISSION_GROUPS: { label: string; permissions: Permission[] }[] =
	[
		{ label: "Desa", permissions: ["village.manage"] },
		{
			label: "Situs web",
			permissions: ["content.write", "content.publish", "budget.manage"],
		},
		{
			label: "Kependudukan",
			permissions: ["resident.read", "resident.sensitive", "resident.write"],
		},
		{
			label: "Sistem",
			permissions: ["audit.read", "user.manage", "role.manage"],
		},
	];

/** The groups a Role editor offers: nothing about residents while off. */
export function permissionGroups(
	residentData: ResidentData,
): typeof PERMISSION_GROUPS {
	if (residentData !== "off") return PERMISSION_GROUPS;
	return PERMISSION_GROUPS.filter(
		(group) => !group.permissions.some((p) => p.startsWith("resident.")),
	);
}

export function can(
	session: SessionInfo | null,
	permission: Permission,
): boolean {
	return session?.user.permissions.includes(permission) ?? false;
}
