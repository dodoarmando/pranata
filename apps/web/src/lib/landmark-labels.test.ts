import { describe, expect, it } from "@rstest/core";
import { CATEGORY_LABELS, landmarkLabel } from "./landmark-labels";

describe("landmarkLabel", () => {
	it("names a known category", () => {
		expect(landmarkLabel("education")).toBe(CATEGORY_LABELS.education);
	});

	it("unknown category reads Lainnya", () => {
		expect(landmarkLabel("harbour")).toBe("Lainnya");
		// A name every object inherits is not a category either.
		expect(landmarkLabel("toString")).toBe("Lainnya");
	});
});
