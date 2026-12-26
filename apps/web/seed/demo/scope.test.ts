import { describe, expect, test } from "@rstest/core";
import { demoScope } from "./scope";

describe("what the demo seed fills", () => {
	test("never a real village", () => {
		expect(demoScope({ resident_data: "real" })).toBe("refuse");
	});

	test("only the website where no residents may be held", () => {
		expect(demoScope({ resident_data: "off" })).toBe("website");
	});

	test("everything where residents are invented", () => {
		expect(demoScope({ resident_data: "demo" })).toBe("everything");
	});
});
