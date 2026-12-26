import { describe, expect, it } from "@rstest/core";
import { ageOn } from "./age";

describe("ageOn", () => {
	it("counts a year on the birthday itself", () => {
		expect(ageOn("2008-11-26", "2026-11-25")).toBe(17);
		expect(ageOn("2008-11-26", "2026-11-26")).toBe(18);
		expect(ageOn("2026-11-25", "2026-11-25")).toBe(0);
	});

	// As PostgreSQL's `age`, which counts for the lists.
	it("lets a leap day's child wait for 1 March", () => {
		expect(ageOn("2008-02-29", "2026-02-28")).toBe(17);
		expect(ageOn("2008-02-29", "2026-03-01")).toBe(18);
	});
});
