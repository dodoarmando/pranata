import { expect, it } from "@rstest/core";
import { renderToStaticMarkup } from "react-dom/server";
import type { PublicPopulation, ShownCount } from "@/api/public/model";
import { Population } from "./population";

const exact = (count: number): ShownCount => ({ kind: "exact", count });

const FIGURES: PublicPopulation = {
	as_of: "2027-01-31",
	demo: false,
	people: exact(1234),
	families: exact(401),
	male: exact(620),
	female: exact(614),
	ages: [exact(91), exact(182), exact(203), exact(604), exact(154)],
	hamlets: [{ name: "Dusun Contoh", people: exact(77), families: exact(33) }],
	education: [{ label: "SD", people: exact(55) }],
	occupation: [{ label: "Petani", people: exact(44) }],
};

/** The section's words, in reading order, one per element. */
function words(figures: PublicPopulation): string[] {
	return renderToStaticMarkup(<Population figures={figures} />)
		.split(/<[^>]*>/)
		.filter(Boolean);
}

it("is absent without figures", () => {
	expect(renderToStaticMarkup(<Population figures={null} />)).toBe("");
});

it("shows the date, the totals, the age bands and the way to the page", () => {
	// Nothing about Hamlets, education or occupation: those stay on the page.
	expect(words(FIGURES)).toEqual([
		"Data penduduk",
		"Keadaan 31 Januari 2027",
		"Data penduduk lengkap",
		"Penduduk",
		"1.234",
		"Keluarga",
		"401",
		"Laki-laki",
		"620",
		"Perempuan",
		"614",
		"Menurut umur",
		"0–4 tahun",
		"91",
		"5–14 tahun",
		"182",
		"15–24 tahun",
		"203",
		"25–59 tahun",
		"604",
		"60 tahun ke atas",
		"154",
	]);
	const html = renderToStaticMarkup(<Population figures={FIGURES} />);
	expect(html).toMatch(/<a href="\/penduduk"[^>]*>Data penduduk lengkap</);
});

it("says that invented figures are invented (D-65)", () => {
	expect(words({ ...FIGURES, demo: true })).toContain(
		"Keadaan 31 Januari 2027 · Data contoh",
	);
});
