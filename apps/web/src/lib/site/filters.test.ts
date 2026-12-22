import { describe, expect, it } from "@rstest/core";
import { categoryChips, knownCategory, yearParam } from "./filters";

const CATEGORIES = [
	{ id: "a", name: "Kesehatan" },
	{ id: "b", name: "Pembangunan" },
];

describe("list filters", () => {
	it("knows no filter and a listed category", () => {
		expect(knownCategory(CATEGORIES, undefined)).toBe(true);
		expect(knownCategory(CATEGORIES, "")).toBe(true);
		expect(knownCategory(CATEGORIES, "b")).toBe(true);
		expect(knownCategory(CATEGORIES, "c")).toBe(false);
	});

	it("puts Semua before one chip per category", () => {
		const href = (id?: string) => (id ? `/x?kategori=${id}` : "/x");
		expect(categoryChips(CATEGORIES, href)).toEqual([
			{ key: "", label: "Semua", href: "/x" },
			{ key: "a", label: "Kesehatan", href: "/x?kategori=a" },
			{ key: "b", label: "Pembangunan", href: "/x?kategori=b" },
		]);
	});

	it("keeps only a four-digit year", () => {
		expect(yearParam("2026")).toBe("2026");
		for (const value of [undefined, "", "26", "20260", "2026a", "-202"]) {
			expect(yearParam(value)).toBe("");
		}
	});
});
