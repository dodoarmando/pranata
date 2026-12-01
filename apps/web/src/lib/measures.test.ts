import { describe, expect, it } from "@rstest/core";
import {
	formatCoordinate,
	km2ToSquareMetres,
	kmToMetres,
	metresToKm,
	parseCoordinate,
	parseDecimal,
	squareMetresToKm2,
} from "./measures";

describe("parseDecimal", () => {
	it("takes a comma or a dot", () => {
		expect(parseDecimal("7,86", 2)).toBe(7.86);
		expect(parseDecimal("7.86", 2)).toBe(7.86);
		expect(parseDecimal(" 12 ", 2)).toBe(12);
	});

	it("refuses more decimals than allowed and anything not a number", () => {
		expect(parseDecimal("7,861", 2)).toBeNull();
		expect(parseDecimal("7,5", 0)).toBeNull();
		expect(parseDecimal("", 2)).toBeNull();
		expect(parseDecimal("abc", 2)).toBeNull();
		expect(parseDecimal("1,2,3", 2)).toBeNull();
	});
});

describe("field helpers", () => {
	it("converts the area to square metres", () => {
		expect(km2ToSquareMetres("7,86")).toBe(7_860_000);
		expect(km2ToSquareMetres("7,861")).toBeNull();
	});

	it("converts the district distance to metres", () => {
		expect(kmToMetres("4,5")).toBe(4_500);
		expect(kmToMetres("4,55")).toBeNull();
	});

	it("formats them back with a decimal comma", () => {
		expect(squareMetresToKm2(7_860_000)).toBe("7,86");
		expect(metresToKm(4_500)).toBe("4,5");
	});
});

describe("coordinates", () => {
	it("parses six decimals with a comma or dot", () => {
		expect(parseCoordinate("-0,500001")).toBe(-0.500001);
		expect(parseCoordinate("101.6")).toBe(101.6);
		expect(parseCoordinate("101,6000001")).toBeNull();
	});

	it("shows a decimal comma", () => {
		expect(formatCoordinate(-0.500001)).toBe("-0,500001");
	});
});
