import { describe, expect, it } from "@rstest/core";
import { formatPlain, formatRupiah, parseRupiah } from "./rupiah";

describe("parseRupiah", () => {
	it("reads whole rupiah with thousands dots, an optional Rp and a ,00", () => {
		expect(parseRupiah("2.420.000.000")).toBe(2_420_000_000);
		expect(parseRupiah("Rp 2.420.000.000")).toBe(2_420_000_000);
		expect(parseRupiah("rp2.420.000.000")).toBe(2_420_000_000);
		expect(parseRupiah("2.420.000.000,00")).toBe(2_420_000_000);
		expect(parseRupiah("1.500,0")).toBe(1500);
		expect(parseRupiah("2420000000")).toBe(2_420_000_000);
		expect(parseRupiah(" 45 000 ")).toBe(45_000);
	});

	it("reads empty text as zero", () => {
		expect(parseRupiah("")).toBe(0);
		expect(parseRupiah("   ")).toBe(0);
		expect(parseRupiah("Rp")).toBe(0);
	});

	it("refuses cents, a minus sign, letters and misplaced dots", () => {
		expect(parseRupiah("1.500,50")).toBeNull();
		expect(parseRupiah("1.500,5")).toBeNull();
		expect(parseRupiah("-5.000")).toBeNull();
		expect(parseRupiah("12abc")).toBeNull();
		expect(parseRupiah("1.5")).toBeNull();
		expect(parseRupiah("1..000")).toBeNull();
		expect(parseRupiah("1.000,")).toBeNull();
	});

	it("refuses more than 10^15", () => {
		expect(parseRupiah("1.000.000.000.000.000")).toBe(1_000_000_000_000_000);
		expect(parseRupiah("1.000.000.000.000.001")).toBeNull();
		expect(parseRupiah("9".repeat(40))).toBeNull();
	});
});

describe("formatRupiah and formatPlain", () => {
	it("groups thousands with dots", () => {
		expect(formatRupiah(45_000_000)).toBe("Rp 45.000.000");
		expect(formatRupiah(0)).toBe("Rp 0");
		expect(formatPlain(2_420_000_000)).toBe("2.420.000.000");
		expect(formatPlain(999)).toBe("999");
	});

	it("keeps the sign of a deficit", () => {
		expect(formatRupiah(-57_000_000)).toBe("-Rp 57.000.000");
		expect(formatPlain(-57_000_000)).toBe("-57.000.000");
	});
});
