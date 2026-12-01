import { describe, expect, it } from "@rstest/core";
import { keyDelta, step } from "./login-carousel";

describe("step", () => {
	it("wraps forward past the last slide", () => {
		expect(step(4, 1, 5)).toBe(0);
	});

	it("wraps backward past the first slide", () => {
		expect(step(0, -1, 5)).toBe(4);
	});

	it("moves within the range", () => {
		expect(step(2, 1, 5)).toBe(3);
	});
});

describe("keyDelta", () => {
	it("moves forward on ArrowRight, wrapping at the last slide", () => {
		expect(step(4, keyDelta("ArrowRight"), 5)).toBe(0);
	});

	it("moves back on ArrowLeft, wrapping at the first slide", () => {
		expect(step(0, keyDelta("ArrowLeft"), 5)).toBe(4);
	});

	it("ignores other keys", () => {
		expect(keyDelta("Enter")).toBe(0);
	});
});
