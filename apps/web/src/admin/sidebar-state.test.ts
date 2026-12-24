import { describe, expect, it } from "@rstest/core";
import { menuStartsOpen } from "./sidebar-state";

describe("menuStartsOpen", () => {
	it("starts open on a device that never toggled it", () => {
		expect(menuStartsOpen("")).toBe(true);
		expect(menuStartsOpen("other=false")).toBe(true);
	});

	it("follows the last toggle", () => {
		expect(menuStartsOpen("sidebar_state=true")).toBe(true);
		expect(menuStartsOpen("sidebar_state=false")).toBe(false);
		expect(menuStartsOpen("a=1; sidebar_state=false; b=2")).toBe(false);
	});

	it("is not fooled by a cookie whose name only ends alike", () => {
		expect(menuStartsOpen("my_sidebar_state=false")).toBe(true);
	});
});
