import { describe, expect, it } from "@rstest/core";
import type { Permission } from "@/api/generated/model";
import { NAV, type NavGroup, visibleNav } from "./nav";

const ALL: Permission[] = [
	"village.manage",
	"content.write",
	"content.publish",
	"budget.manage",
	"audit.read",
	"user.manage",
	"role.manage",
];

describe("NAV", () => {
	it("leaves no Situs web item without a route", () => {
		const site = NAV.find((group) => group.label === "Situs web");
		expect(site?.items.length).toBeGreaterThan(0);
		expect(site?.items.filter((item) => item.to === null)).toEqual([]);
	});
});

describe("visibleNav", () => {
	it("shows only the groups that have an enabled item", () => {
		const groups = visibleNav(ALL);
		expect(groups.map((g) => g.label)).toEqual(["Desa", "Situs web", "Sistem"]);
		expect(groups[0]?.items).toEqual([
			{ label: "Profil desa", to: "/admin/desa/profil" },
			{ label: "Wilayah", to: "/admin/desa/wilayah" },
			{ label: "Peta", to: "/admin/desa/peta" },
			{ label: "Perangkat desa", to: "/admin/desa/perangkat" },
			{ label: "Lembaga desa", to: "/admin/desa/lembaga" },
			{ label: "Indeks Desa", to: "/admin/desa/indeks-desa" },
			{ label: "Pengaturan desa", to: "/admin/desa/pengaturan" },
		]);
		expect(groups[1]?.items).toEqual([
			{ label: "Hero beranda", to: "/admin/situs/hero" },
			{ label: "Sambutan Kepala Desa", to: "/admin/situs/sambutan" },
			{ label: "Berita", to: "/admin/situs/berita" },
			{ label: "Pengumuman", to: "/admin/situs/pengumuman" },
			{ label: "Agenda", to: "/admin/situs/agenda" },
			{ label: "Halaman", to: "/admin/situs/halaman" },
			{ label: "Galeri", to: "/admin/situs/galeri" },
			{ label: "Kontak penting", to: "/admin/situs/kontak" },
			{ label: "Mitra", to: "/admin/situs/mitra" },
			{ label: "Tautan cepat", to: "/admin/situs/tautan-cepat" },
			{ label: "Dokumen transparansi", to: "/admin/situs/dokumen" },
			{ label: "Ringkasan APBDes", to: "/admin/situs/apbdes" },
		]);
		expect(groups[2]?.items).toEqual([
			{ label: "Pengguna", to: "/admin/sistem/pengguna" },
			{ label: "Peran", to: "/admin/sistem/peran" },
			{ label: "Log audit", to: "/admin/sistem/log-audit" },
		]);
	});

	it("hides items whose permission the user lacks", () => {
		expect(visibleNav(["audit.read"]).map((g) => g.label)).toEqual(["Sistem"]);
		expect(visibleNav(["budget.manage"])).toEqual([
			{
				label: "Situs web",
				icon: visibleNav(ALL)[1]?.icon,
				items: [{ label: "Ringkasan APBDes", to: "/admin/situs/apbdes" }],
			},
		]);
	});

	it("shows an any-of item for either of its permissions", () => {
		const anyOf: NavGroup[] = [
			{
				label: "Situs web",
				icon: visibleNav(ALL)[0]?.icon as NavGroup["icon"],
				items: [
					{
						label: "Berita",
						to: "/admin/desa/profil",
						permission: ["content.write", "content.publish"],
					},
				],
			},
		];
		for (const permission of ["content.write", "content.publish"] as const) {
			expect(visibleNav([permission], anyOf)[0]?.items).toEqual([
				{ label: "Berita", to: "/admin/desa/profil" },
			]);
		}
		expect(visibleNav(["village.manage"], anyOf)).toEqual([]);
	});

	it("shows every enabled item, including the Sistem group, with all permissions", () => {
		const enabled: NavGroup[] = [
			{
				label: "Sistem",
				icon: visibleNav(ALL)[0]?.icon as NavGroup["icon"],
				items: [
					{
						label: "Pengguna",
						to: "/admin/desa/profil",
						permission: "user.manage",
					},
					{
						label: "Peran",
						to: "/admin/desa/profil",
						permission: "role.manage",
					},
					{ label: "Umum", to: "/admin/desa/profil", permission: null },
				],
			},
		];
		expect(visibleNav(ALL, enabled)[0]?.items.map((i) => i.label)).toEqual([
			"Pengguna",
			"Peran",
			"Umum",
		]);
		expect(visibleNav([], enabled)[0]?.items.map((i) => i.label)).toEqual([
			"Umum",
		]);
	});
});
