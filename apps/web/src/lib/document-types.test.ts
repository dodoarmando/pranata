import { describe, expect, it } from "@rstest/core";
import { formatBytes, groupOf } from "./document-types";

describe("groupOf", () => {
	it("names the filter group of a type", () => {
		expect(groupOf("rpjmdes")).toBe("Perencanaan");
		expect(groupOf("apbdes_amendment")).toBe("APBDes");
	});

	it("has no group for other documents", () => {
		expect(groupOf("other")).toBeNull();
	});
});

describe("formatBytes", () => {
	it("uses the decimal comma and the unit that fits", () => {
		expect(formatBytes(1_258_291)).toBe("1,2 MB");
		expect(formatBytes(1_003_520)).toBe("980 KB");
		expect(formatBytes(512)).toBe("512 B");
	});
});
