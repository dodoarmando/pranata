import { describe, expect, it } from "@rstest/core";
import { keyed } from "./keys";

describe("keyed", () => {
	it("suffixes repeats", () => {
		const rows = keyed(["a", "b", "a", "a"], (text) => text);
		expect(rows.map((row) => row.key)).toEqual(["a", "b", "a~2", "a~3"]);
		expect(rows.map((row) => row.item)).toEqual(["a", "b", "a", "a"]);
	});

	it("leaves unique keys as they are", () => {
		const rows = keyed([{ id: "x" }, { id: "y" }], (item) => item.id);
		expect(rows.map((row) => row.key)).toEqual(["x", "y"]);
	});
});
