import { describe, expect, it } from "@rstest/core";
import { parsePlainSearch, stringifyPlainSearch } from "./plain-search";

describe("plain search parameters", () => {
	it("parses every value as a string", () => {
		expect(parsePlainSearch("?halaman=2&tahun=2026&q=true")).toEqual({
			halaman: "2",
			tahun: "2026",
			q: "true",
		});
	});

	it("writes strings without quotes", () => {
		expect(stringifyPlainSearch({ halaman: "2" })).toBe("?halaman=2");
		expect(stringifyPlainSearch({ q: "air bersih", tab: "draft" })).toBe(
			"?q=air+bersih&tab=draft",
		);
	});

	it("round-trips", () => {
		const search = { halaman: "2", kategori: "0192f2c4", ke: "/admin" };
		expect(parsePlainSearch(stringifyPlainSearch(search))).toEqual(search);
	});

	it("writes nothing for no parameters", () => {
		expect(stringifyPlainSearch({})).toBe("");
	});
});
