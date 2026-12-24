import { describe, expect, it } from "@rstest/core";
import type { PublicContactGroup, PublicGovernment } from "@/api/public/model";
import { searchDirectory, withoutTitle } from "./directory-search";

const GROUPS = [
	{
		category: { id: "1", name: "Kesehatan" },
		contacts: [
			{
				name: "Bidan desa",
				phone: "0812-0000-0103",
				tel: "tel:081200000103",
				description: "Persalinan, siaga 24 jam",
			},
			{ name: "Ambulans", phone: "119", tel: "tel:119", description: null },
		],
	},
] as unknown as PublicContactGroup[];
const holder = (title: string, name: string | null) => ({
	title,
	official: name ? { name } : null,
});
const GOVERNMENT = {
	head: holder("Kepala Desa", "Suparman Hadi"),
	officials: [
		holder("Kepala Dusun Mekar Sari", "Slamét Riyadi"),
		holder("Kepala Dusun Karya Bakti", null),
	],
} as unknown as PublicGovernment;

const names = (query: string) => {
	const { contacts, people } = searchDirectory(query, GROUPS, GOVERNMENT);
	return [...contacts, ...people].map((hit) => hit.name);
};

describe("searchDirectory", () => {
	it("finds a contact by name, purpose and category", () => {
		expect(names("bidan")).toEqual(["Bidan desa"]);
		expect(names("persalinan")).toEqual(["Bidan desa"]);
		expect(names("KESEHATAN")).toEqual(["Bidan desa", "Ambulans"]);
	});

	it("finds an official by title or name, and skips a vacant Position", () => {
		expect(names("kepala dusun")).toEqual(["Slamét Riyadi"]);
		expect(names("slamet")).toEqual(["Slamét Riyadi"]);
	});

	it("wants every word, and finds nothing for none", () => {
		expect(names("bidan dusun")).toEqual([]);
		expect(names("  ")).toEqual([]);
		expect(searchDirectory("bidan", [], null).contacts).toEqual([]);
	});
});

describe("withoutTitle", () => {
	it("drops the title an excerpt opens with, and nothing else", () => {
		expect(withoutTitle("Posyandu Balita buka lagi", "Posyandu Balita")).toBe(
			"buka lagi",
		);
		expect(withoutTitle("…di Posyandu Balita", "Posyandu Balita")).toBe(
			"…di Posyandu Balita",
		);
	});
});
