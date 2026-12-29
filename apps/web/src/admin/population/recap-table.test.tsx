import { expect, it } from "@rstest/core";
import { renderToStaticMarkup } from "react-dom/server";
import type { MonthDetail } from "@/api/generated/model";
import { counts, four, monthDetail } from "./month-fixture";
import { RecapTable } from "./recap-table";

const draw = (detail: MonthDetail) =>
	renderToStaticMarkup(<RecapTable detail={detail} term="Dusun" />);

/** The text of each cell, row by row. */
const cellsOf = (html: string) =>
	[...html.matchAll(/<tr[^>]*>(.*?)<\/tr>/gs)].map(([, row = ""]) =>
		[...row.matchAll(/<t[hd][^>]*>(.*?)<\/t[hd]>/gs)].map(([, cell = ""]) =>
			cell.replaceAll(/<[^>]+>/g, " ").trim(),
		),
	);

it("shows opening, the four movements, closing and notes per Hamlet", () => {
	const [groups, columns, hamlet, total] = cellsOf(
		draw(
			monthDetail({
				rows: [
					{
						id: "h1",
						name: "Mawar",
						counts: counts(),
						notes: ["1 orang pindah ke Dusun Melati"],
					},
				],
			}),
		),
	);
	expect(groups).toEqual([
		"Dusun",
		"Awal bulan",
		"Lahir",
		"Datang",
		"Meninggal",
		"Pindah",
		"Akhir bulan",
		"Keterangan",
	]);
	const ends = ["L", "P", "KK", "Anggota", "Jiwa"];
	expect(columns).toEqual([...ends, ..."LPLPLPLP".split(""), ...ends]);
	expect(hamlet).toEqual([
		"Dusun Mawar",
		...["61", "62", "40", "83", "123"],
		...["1", "2", "4", "3", "5", "0", "0", "6"],
		...["63", "64", "41", "86", "127"],
		"1 orang pindah ke Dusun Melati",
	]);
	expect(total?.[0]).toBe("Seluruh desa");
	expect(total?.slice(1, 6)).toEqual(["61", "62", "40", "83", "123"]);
});

it("tells foreigners apart when there is one anywhere", () => {
	const some = counts({ left: four(0, 6, 1) });
	const html = draw(monthDetail({ total: some }));
	expect(cellsOf(html)[1]?.slice(0, 4)).toEqual([
		"WNA L",
		"WNA P",
		"WNI L",
		"WNI P",
	]);
	// The figures stand under their own heading, as in the book B.3.
	expect(cellsOf(html)[3]?.slice(20, 24)).toEqual(["1", "0", "0", "6"]);
	// Two more columns in each of the six groups.
	expect(cellsOf(html)[1]).toHaveLength(18 + 12);
});

it("is a table with a caption and headers, in a frame that takes the focus", () => {
	const html = draw(monthDetail());
	expect(html).toMatch(
		/<caption[^>]*><span[^>]*>Jumlah penduduk Desember 2026/,
	);
	expect(html).toContain('scope="colgroup"');
	expect(html).toContain('scope="col"');
	expect(html).toContain('scope="row"');
	const frame = /<div[^>]*overflow-x-auto[^>]*>/.exec(html)?.[0];
	expect(frame).toContain('tabindex="0"');
	expect(frame).toContain('role="region"');
	expect(frame).toMatch(/aria-label(ledby)?="/);
});
