import { describe, expect, it } from "@rstest/core";
import { FileTextIcon } from "lucide-react";
import type { Permission, ResidentData } from "@/api/generated/model";
import { NAV, type NavGroup, placeOf, visibleNav } from "./nav";

const ALL: Permission[] = [
	"village.manage",
	"content.write",
	"content.publish",
	"budget.manage",
	"resident.read",
	"resident.sensitive",
	"resident.write",
	"audit.read",
	"user.manage",
	"role.manage",
];

const menuOf = (
	permissions: Permission[],
	groups?: NavGroup[],
	residentData: ResidentData = "demo",
	populationLocked = false,
) =>
	visibleNav(permissions, residentData, populationLocked, groups).map(
		(group) => [group.label, group.items.map((item) => item.label)],
	);

describe("NAV", () => {
	it("plans only the groups of later releases", () => {
		const planned = NAV.filter((group) =>
			group.items.some((item) => item.to === null),
		);
		expect(planned.map((group) => group.label)).toEqual(["Surat"]);
	});

	// Minimised, the menu shows nothing but the groups' icons.
	it("gives every group an icon of its own", () => {
		const icons = NAV.map((group) => group.icon);
		expect(new Set(icons).size).toBe(icons.length);
	});

	it("gives every item an icon of its own", () => {
		const items = NAV.flatMap((group) => group.items).flatMap((item) =>
			item.to === null ? [] : [item],
		);
		expect(new Set(items.map((item) => item.icon)).size).toBe(items.length);
	});

	it("keeps every group short enough to scan", () => {
		for (const locked of [false, true]) {
			for (const group of visibleNav(ALL, "demo", locked)) {
				expect(group.items.length, group.label).toBeLessThanOrEqual(7);
			}
		}
	});
});

describe("visibleNav", () => {
	it("shows only the groups that have an enabled item", () => {
		expect(menuOf(ALL)).toEqual([
			["Konten situs", ["Berita", "Pengumuman", "Agenda", "Galeri", "Halaman"]],
			[
				"Halaman depan",
				["Foto pembuka", "Sambutan Kepala Desa", "Tautan cepat", "Mitra"],
			],
			[
				"Informasi publik",
				["Dokumen transparansi", "Ringkasan APBDes", "Kontak penting"],
			],
			[
				"Desa",
				[
					"Profil desa",
					"Wilayah",
					"Peta",
					"Perangkat desa",
					"Lembaga desa",
					"Indeks Desa",
					"Pengaturan desa",
				],
			],
			[
				"Kependudukan",
				[
					"Data awal",
					"Penduduk",
					"Keluarga",
					"Penduduk sementara",
					"Cetak buku dan daftar",
				],
			],
			["Sistem", ["Pengguna", "Peran", "Log audit"]],
		]);
	});

	it("shows nothing about residents while the switch is off", () => {
		const groups = (residentData: ResidentData) =>
			menuOf(ALL, undefined, residentData).map(([label]) => label);
		expect(groups("off")).not.toContain("Kependudukan");
		expect(groups("off")).toHaveLength(groups("demo").length - 1);
		expect(groups("demo")).toContain("Kependudukan");
		expect(groups("real")).toContain("Kependudukan");
	});

	it("swaps Data awal for Peristiwa and Rekap bulanan once the data is locked", () => {
		const population = (locked: boolean) =>
			menuOf(["resident.read"], undefined, "real", locked);
		expect(population(false)).toEqual([
			[
				"Kependudukan",
				[
					"Data awal",
					"Penduduk",
					"Keluarga",
					"Penduduk sementara",
					"Cetak buku dan daftar",
				],
			],
		]);
		expect(population(true)).toEqual([
			[
				"Kependudukan",
				[
					"Penduduk",
					"Keluarga",
					"Peristiwa",
					"Penduduk sementara",
					"Rekap bulanan",
					"Cetak buku dan daftar",
				],
			],
		]);
	});

	it("hides items whose permission the user lacks", () => {
		expect(menuOf(["audit.read"])).toEqual([["Sistem", ["Log audit"]]]);
		expect(menuOf(["budget.manage"])).toEqual([
			["Informasi publik", ["Ringkasan APBDes"]],
		]);
	});

	it("shows an any-of item for either of its permissions", () => {
		const news = NAV.flatMap((group) => group.items).find(
			(item) => item.label === "Berita",
		);
		const anyOf = [
			{ label: "Konten situs", icon: FileTextIcon, items: news ? [news] : [] },
		];
		for (const permission of ["content.write", "content.publish"] as const) {
			expect(menuOf([permission], anyOf)).toEqual([
				["Konten situs", ["Berita"]],
			]);
		}
		expect(menuOf(["village.manage"], anyOf)).toEqual([]);
	});

	it("shows an item without a permission to everyone", () => {
		const [first] = NAV[0]?.items ?? [];
		if (!first) throw new Error("the menu is empty");
		const open = [
			{
				label: "Umum",
				icon: FileTextIcon,
				items: [{ ...first, permission: null }],
			},
		];
		expect(menuOf([], open)).toEqual([["Umum", [first.label]]]);
	});
});

describe("placeOf", () => {
	const groups = visibleNav(ALL, "demo", false);

	it("names the group and the item of a screen", () => {
		const place = placeOf(groups, "/admin/situs/berita");
		expect(place?.group).toBe("Konten situs");
		expect(place?.item.label).toBe("Berita");
		expect(place?.item.site).toBe("/berita");
		expect(place?.inside).toBe(false);
	});

	it("knows a screen inside an item", () => {
		for (const path of ["/admin/situs/berita/baru", "/admin/situs/berita/1"]) {
			const place = placeOf(groups, path);
			expect(place?.item.label).toBe("Berita");
			expect(place?.inside).toBe(true);
		}
	});

	it("puts a Family's form under Keluarga", () => {
		const place = placeOf(groups, "/admin/kependudukan/keluarga/1/ubah");
		expect(place?.item.label).toBe("Keluarga");
		expect(place?.inside).toBe(true);
	});

	it("has no place for the home screen or an unknown address", () => {
		expect(placeOf(groups, "/admin")).toBeNull();
		expect(placeOf(groups, "/admin/situs/beritas")).toBeNull();
	});
});
