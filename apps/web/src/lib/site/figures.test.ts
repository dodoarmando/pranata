import { describe, expect, it } from "@rstest/core";
import { asOfNote, barWidths, shownCount } from "./figures";

const exact = (count: number) => ({ kind: "exact", count }) as const;

describe("shownCount", () => {
	it("says an exact figure with the thousands separator, also 0", () => {
		expect(shownCount(exact(1234))).toBe("1.234");
		expect(shownCount(exact(0))).toBe("0");
	});

	it("says a folded or hidden figure in words", () => {
		expect(shownCount({ kind: "under_five" })).toBe("kurang dari 5");
		expect(shownCount({ kind: "five_or_more" })).toBe("5 atau lebih");
		expect(shownCount({ kind: "withheld" })).toBe("tidak ditampilkan");
	});
});

describe("barWidths", () => {
	it("is a share of the largest exact figure, and nothing for words", () => {
		expect(barWidths([exact(50), { kind: "under_five" }, exact(100)])).toEqual([
			50,
			null,
			100,
		]);
	});

	it("never divides by nothing", () => {
		expect(barWidths([{ kind: "withheld" }, { kind: "five_or_more" }])).toEqual(
			[null, null],
		);
		expect(barWidths([exact(0), exact(0)])).toEqual([0, 0]);
		expect(barWidths([])).toEqual([]);
	});
});

describe("asOfNote", () => {
	it("dates the figures, and says when the people are invented", () => {
		const as_of = "2027-01-31";
		expect(asOfNote({ as_of, demo: false })).toBe("Keadaan 31 Januari 2027");
		expect(asOfNote({ as_of, demo: true })).toBe(
			"Keadaan 31 Januari 2027 · Data contoh",
		);
	});
});
