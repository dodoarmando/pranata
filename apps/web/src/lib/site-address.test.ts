import { describe, expect, it } from "@rstest/core";
import { toSiteAddress } from "./site-address";

const ORIGIN = "https://sidomukti.desa.id";

describe("toSiteAddress", () => {
	it("cuts a whole address on this site to its path", () => {
		expect(toSiteAddress(`${ORIGIN}/berita?kategori=umum`, ORIGIN)).toBe(
			"/berita?kategori=umum",
		);
		expect(toSiteAddress(`${ORIGIN}/`, ORIGIN)).toBe("/");
	});

	it("leaves everything else as it was typed", () => {
		for (const typed of [
			"/berita",
			"",
			ORIGIN,
			"https://lain.id/berita",
			"https://sidomukti.desa.id.lain.id/x",
		]) {
			expect(toSiteAddress(typed, ORIGIN)).toBe(typed);
		}
	});
});
