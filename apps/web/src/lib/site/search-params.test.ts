import { describe, expect, it } from "@rstest/core";
import {
	DOCUMENT_TYPE_SLUGS,
	fromSlug,
	SEARCH_KIND_SLUGS,
	searchQuery,
} from "./search-params";

describe("slugs", () => {
	it("slugs round trip", () => {
		for (const [type, slug] of Object.entries(DOCUMENT_TYPE_SLUGS))
			expect(fromSlug(DOCUMENT_TYPE_SLUGS, slug)).toBe(type);
		for (const [kind, slug] of Object.entries(SEARCH_KIND_SLUGS))
			expect(fromSlug(SEARCH_KIND_SLUGS, slug)).toBe(kind);
	});

	it("unknown slug is undefined", () => {
		expect(fromSlug(DOCUMENT_TYPE_SLUGS, "nope")).toBeUndefined();
		expect(fromSlug(DOCUMENT_TYPE_SLUGS, "apbdes_amendment")).toBeUndefined();
		expect(fromSlug(SEARCH_KIND_SLUGS, "")).toBeUndefined();
		expect(fromSlug(SEARCH_KIND_SLUGS, undefined)).toBeUndefined();
		expect(fromSlug(SEARCH_KIND_SLUGS, "toString")).toBeUndefined();
	});
});

describe("searchQuery", () => {
	it("query is trimmed and cut to 100", () => {
		expect(searchQuery("  rapat  ")).toEqual({ q: "rapat", tooShort: false });
		expect(searchQuery("a".repeat(101))).toEqual({
			q: "a".repeat(100),
			tooShort: false,
		});
	});

	it("searchQuery trims after cutting", () => {
		expect(searchQuery(`${"a".repeat(99)} lagi`)).toEqual({
			q: "a".repeat(99),
			tooShort: false,
		});
	});

	it("flags queries under 2 characters", () => {
		expect(searchQuery(undefined)).toEqual({ q: "", tooShort: true });
		expect(searchQuery(" a ")).toEqual({ q: "a", tooShort: true });
		expect(searchQuery("ab").tooShort).toBe(false);
	});
});
