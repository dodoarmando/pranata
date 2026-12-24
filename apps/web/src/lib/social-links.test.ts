import { describe, expect, it } from "@rstest/core";
import type { SocialKind } from "@/api/generated/model";
import { isSocialLink, SOCIAL_EXAMPLES, withHttps } from "./social-links";

describe("withHttps", () => {
	it("adds https:// to an address that only lacks it", () => {
		expect(withHttps(" facebook.com/desa ")).toBe("https://facebook.com/desa");
		expect(withHttps("www.youtube.com/@desa")).toBe(
			"https://www.youtube.com/@desa",
		);
	});

	it("leaves everything else alone", () => {
		for (const typed of [
			"https://x.com/desa",
			"http://x.com/desa",
			"@desa",
			"",
		]) {
			expect(withHttps(typed)).toBe(typed);
		}
		expect(withHttps("Desa Sidomukti")).toBe("Desa Sidomukti");
	});
});

describe("isSocialLink", () => {
	it("takes the example shown under each field", () => {
		for (const [kind, example] of Object.entries(SOCIAL_EXAMPLES)) {
			expect(isSocialLink(kind as SocialKind, withHttps(example)), kind).toBe(
				true,
			);
		}
	});

	it("refuses a name, another network and plain http", () => {
		expect(isSocialLink("facebook", "@desa")).toBe(false);
		expect(isSocialLink("facebook", "https://instagram.com/desa")).toBe(false);
		expect(isSocialLink("x", "http://x.com/desa")).toBe(false);
		expect(isSocialLink("x", "https://netflix.com/desa")).toBe(false);
	});
});
