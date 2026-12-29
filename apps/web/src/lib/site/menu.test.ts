import { describe, expect, it } from "@rstest/core";
import type { PublicPageLink } from "@/api/public/model";
import { buildMenu, groupOf, type MenuEntry } from "./menu";

const page = (
	parent_menu: PublicPageLink["parent_menu"],
	slug: string,
	title: string,
): PublicPageLink => ({ parent_menu, slug, title });

function entry(menu: MenuEntry[], label: string): MenuEntry | undefined {
	return menu.find((e) => e.label === label);
}

describe("buildMenu", () => {
	it("fixed menu without pages", () => {
		expect(buildMenu([], false)).toEqual([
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
				],
			},
			{ label: "Pemerintahan", to: "/pemerintahan" },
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
				],
			},
			{ label: "Dokumen", to: "/dokumen" },
			{ label: "Kontak", to: "/kontak" },
		]);
	});

	it("pages join their menu in order", () => {
		const menu = buildMenu(
			[
				page("profile", "sejarah", "Sejarah"),
				page("profile", "lambang", "Lambang Desa"),
				page("village_data", "potensi", "Potensi Desa"),
				page("information", "layanan", "Layanan Kependudukan"),
			],
			false,
		);
		expect(entry(menu, "Profil")?.children?.slice(3)).toEqual([
			{ label: "Sejarah", to: "/halaman/sejarah" },
			{ label: "Lambang Desa", to: "/halaman/lambang" },
		]);
		expect(entry(menu, "Data Desa")?.children?.at(-1)).toEqual({
			label: "Potensi Desa",
			to: "/halaman/potensi",
		});
		expect(entry(menu, "Informasi")?.children?.at(-1)).toEqual({
			label: "Layanan Kependudukan",
			to: "/halaman/layanan",
		});
		expect(entry(menu, "Pemerintahan")).toEqual({
			label: "Pemerintahan",
			to: "/pemerintahan",
		});
	});

	it("government pages turn pemerintahan into a group", () => {
		const menu = buildMenu(
			[page("government", "bpd", "Badan Permusyawaratan")],
			false,
		);
		expect(entry(menu, "Pemerintahan")).toEqual({
			label: "Pemerintahan",
			menu: "government",
			children: [
				{ label: "Struktur pemerintahan", to: "/pemerintahan" },
				{ label: "Badan Permusyawaratan", to: "/halaman/bpd" },
			],
		});
	});

	it("names no population without figures", () => {
		const labels = buildMenu([], false).flatMap((e) => [
			e.label,
			...(e.children ?? []).map((c) => c.label),
		]);
		expect(labels.some((label) => /penduduk/i.test(label))).toBe(false);
	});

	it("lists Data Penduduk after Indeks Desa and before the Pages", () => {
		const menu = buildMenu(
			[page("village_data", "potensi", "Potensi Desa")],
			true,
		);
		expect(entry(menu, "Data Desa")?.children?.slice(1)).toEqual([
			{
				label: "Indeks Desa",
				hint: "Status dan skor dari kementerian",
				to: "/indeks-desa",
			},
			{
				label: "Data Penduduk",
				hint: "Jumlah warga dan keluarga",
				to: "/penduduk",
			},
			{ label: "Potensi Desa", to: "/halaman/potensi" },
		]);
		expect(groupOf(menu, "/penduduk")?.label).toBe("Data Desa");
	});
});

describe("groupOf", () => {
	const menu = buildMenu(
		[
			page("profile", "sejarah", "Sejarah Desa"),
			page("information", "layanan", "Layanan Kependudukan"),
		],
		false,
	);

	it("finds the group that lists the address", () => {
		expect(groupOf(menu, "/halaman/sejarah")?.label).toBe("Profil");
		expect(groupOf(menu, "/halaman/layanan")?.label).toBe("Informasi");
		expect(groupOf(menu, "/apbdes")?.label).toBe("Data Desa");
	});

	it("is undefined for an address outside every group", () => {
		expect(groupOf(menu, "/kontak")).toBeUndefined();
		expect(groupOf(menu, "/halaman/tidak-ada")).toBeUndefined();
	});
});
