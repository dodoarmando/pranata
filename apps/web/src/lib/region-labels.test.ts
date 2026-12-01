import { describe, expect, it } from "@rstest/core";
import { hamletLabel, headTitle, unitNumber } from "./region-labels";

describe("region labels", () => {
	it("pads a unit number to three digits", () => {
		expect(unitNumber(7)).toBe("007");
		expect(unitNumber(12)).toBe("012");
		expect(unitNumber(123)).toBe("123");
	});

	it("puts the Hamlet term before its name", () => {
		expect(hamletLabel("Banjar", "I Cikadu")).toBe("Banjar I Cikadu");
	});

	it("names the head of a Hamlet after the term", () => {
		expect(headTitle("Banjar")).toBe("Kepala Banjar");
	});
});
