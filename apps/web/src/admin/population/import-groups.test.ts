import { describe, expect, it } from "@rstest/core";
import type { ImportCode, RefusedFamily } from "@/api/generated/model";
import { noteGroups, refusedGroups } from "./import-groups";

function refused(
	row: number,
	problems: [ImportCode, string?][],
	place = "RT 001 RW 001 MAWAR",
): RefusedFamily {
	return {
		row,
		place,
		head_name: `KEPALA ${row}`,
		problems: problems.map(([code, name]) => ({ code, row, name })),
		draft: { members: [{ name: `KEPALA ${row}` }] },
	};
}

const rowsOf = (families: readonly RefusedFamily[]) =>
	families.map(({ row }) => row);

describe("refusedGroups", () => {
	it("puts each Family once, under what stops it first", () => {
		const groups = refusedGroups(
			[
				refused(2, [["head_missing"], ["nik_digits"]]),
				refused(9, [["head_twice"], ["person_twice"]]),
				refused(14, [["head_missing"]]),
			],
			true,
		);
		expect(
			groups.map(({ code, places }) => [
				code,
				places.map((place) => rowsOf(place.families)),
			]),
		).toEqual([
			["head_missing", [[2, 14]]],
			["head_twice", [[9]]],
		]);
	});

	it("starts with what one step elsewhere settles for many", () => {
		const groups = refusedGroups(
			[
				refused(2, [["head_missing"]]),
				refused(3, [["relationship_unknown"]]),
				refused(4, [["rt_unknown"]]),
			],
			true,
		);
		expect(groups.map(({ code }) => code)).toEqual([
			"rt_unknown",
			"relationship_unknown",
			"head_missing",
		]);
	});

	it("splits unknown RTs by place, whatever the Hamlet is spelled like", () => {
		const families = [
			refused(2, [["rt_unknown"]], "RT 009 RW 001 MAWAR"),
			refused(3, [["rt_unknown"]], "RT 004 RW 001 MAWAR"),
			refused(4, [["rt_unknown"]], "RT 009 RW 001 Dsn. Mawar"),
		];
		const places = (hasRw: boolean) =>
			refusedGroups(families, hasRw)[0]?.places.map((place) => [
				place.name,
				rowsOf(place.families),
			]);
		expect(places(true)).toEqual([
			["RT 004 RW 001 MAWAR", [3]],
			["RT 009 RW 001 MAWAR", [2, 4]],
		]);
		// Without RWs the Hamlet is what leads to the place.
		expect(places(false)).toHaveLength(3);
	});

	it("does not ask for an RT for a line of totals", () => {
		const totals = {
			...refused(30, [["rt_unknown"], ["name_missing"]], "RW JUMLAH"),
			head_name: null,
			draft: { members: [{ name: null }] },
		};
		expect(refusedGroups([totals], true).map(({ code }) => code)).toEqual([
			"name_missing",
		]);
	});

	it("sets the two cards of one person side by side", () => {
		const [group] = refusedGroups(
			[
				refused(2, [["person_twice", "YUSUF"]]),
				refused(5, [["person_twice", "ANI"]]),
				refused(90, [["person_twice", "Yusuf"]]),
				refused(91, [["person_twice", "ANI"]]),
			],
			true,
		);
		expect(rowsOf(group?.places[0]?.families ?? [])).toEqual([5, 91, 2, 90]);
	});
});

describe("noteGroups", () => {
	it("gathers the lines of each code in the order of the file", () => {
		expect(
			noteGroups([
				{ code: "nik_digits", row: 7, name: "SUMINAH" },
				{ code: "nik_sex", row: 9, name: "MARLINA" },
				{ code: "nik_digits", row: 8, name: "AGUS" },
				// Two texts of one person.
				{ code: "text_too_long", row: 8, name: "AGUS" },
				{ code: "text_too_long", row: 8, name: "AGUS" },
			]).map(({ code, lines }) => [code, lines.map(({ row }) => row)]),
		).toEqual([
			["nik_digits", [7, 8]],
			["text_too_long", [8]],
			["nik_sex", [9]],
		]);
	});
});
