import { describe, expect, it } from "@rstest/core";
import { pageHref, pageLinks, pageParam } from "./pagination";

describe("pageParam", () => {
	it("reads a plain page number", () => {
		expect(pageParam("1")).toBe(1);
		expect(pageParam("12")).toBe(12);
		expect(pageParam("9999")).toBe(9999);
	});

	it("page param rejects junk", () => {
		for (const junk of ["0", "-1", "2a", "", " 2", "1.5", "10000", "01"]) {
			expect(pageParam(junk)).toBe(1);
		}
		expect(pageParam(undefined)).toBe(1);
	});
});

describe("pageLinks", () => {
	it("lists every page when there are few", () => {
		expect(pageLinks(1, 12, 9)).toEqual([1, 2]);
		expect(pageLinks(1, 27, 9)).toEqual([1, 2, 3]);
	});

	it("links show gaps", () => {
		// 120 items at 10 per page: 12 pages.
		expect(pageLinks(1, 120, 10)).toEqual([1, 2, "gap", 12]);
		expect(pageLinks(6, 120, 10)).toEqual([1, "gap", 5, 6, 7, "gap", 12]);
		expect(pageLinks(12, 120, 10)).toEqual([1, "gap", 11, 12]);
	});

	it("has no links for one page or none", () => {
		expect(pageLinks(1, 9, 9)).toEqual([1]);
		expect(pageLinks(1, 0, 9)).toEqual([]);
	});

	it("a page past the end still lists the real pages", () => {
		expect(pageLinks(50, 27, 9)).toEqual([1, 2, 3]);
	});
});

describe("pageHref", () => {
	it("keeps the list's own parameters and sets halaman", () => {
		const query = { halaman: "3", kategori: "c1" };
		expect(pageHref("/berita", query, 2)).toBe("/berita?kategori=c1&halaman=2");
		expect(pageHref("/berita", query, 1)).toBe("/berita?kategori=c1");
		expect(pageHref("/galeri", {}, 1)).toBe("/galeri");
		expect(pageHref("/galeri", {}, 4)).toBe("/galeri?halaman=4");
	});
});
