import { describe, expect, it } from "@rstest/core";
import { contrastWithWhite } from "./colour";

describe("contrastWithWhite", () => {
	it("reads the product colour with white text", () => {
		expect(contrastWithWhite("#006D4B")).toBeGreaterThanOrEqual(4.5);
	});

	it("flags yellow as too light for white text", () => {
		expect(contrastWithWhite("#ffd500")).toBeLessThan(4.5);
	});

	it("gives black the maximum and white the minimum", () => {
		expect(contrastWithWhite("#000000")).toBeCloseTo(21, 1);
		expect(contrastWithWhite("#ffffff")).toBeCloseTo(1, 3);
	});

	it("counts a malformed value as white", () => {
		expect(contrastWithWhite("#06d")).toBeCloseTo(1, 3);
	});
});
