import { describe, expect, it } from "@rstest/core";
import { move } from "./reorder";

describe("move", () => {
	it("moves an item to the front", () => {
		expect(move(["a", "b", "c"], 2, 0)).toEqual(["c", "a", "b"]);
	});

	it("moves an item down", () => {
		expect(move(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
	});

	it("returns an unchanged copy when out of range", () => {
		const items = ["a"];
		const result = move(items, 0, 3);
		expect(result).toEqual(["a"]);
		expect(result).not.toBe(items);
		expect(move(["a", "b"], -1, 0)).toEqual(["a", "b"]);
	});

	it("does not change its input", () => {
		const items = ["a", "b", "c"];
		move(items, 2, 0);
		expect(items).toEqual(["a", "b", "c"]);
	});
});
