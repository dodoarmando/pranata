import { describe, expect, it } from "@rstest/core";
import {
	can,
	isIncluded,
	PERMISSION_GROUPS,
	PERMISSION_LABELS,
	permissionGroups,
	withImplied,
} from "./permissions";

describe("PERMISSION_GROUPS", () => {
	it("covers every labelled permission exactly once", () => {
		const grouped = PERMISSION_GROUPS.flatMap((g) => g.permissions).sort();
		expect(grouped).toEqual(Object.keys(PERMISSION_LABELS).sort());
	});
});

describe("permissionGroups", () => {
	const offered = (residentData: "off" | "demo") =>
		permissionGroups(residentData).flatMap((g) => g.permissions);

	it("offers no population permission while the switch is off", () => {
		expect(offered("off").filter((p) => p.startsWith("resident."))).toEqual([]);
		expect(offered("off")).toContain("village.manage");
	});

	it("offers all of them otherwise", () => {
		expect(offered("demo").sort()).toEqual(
			Object.keys(PERMISSION_LABELS).sort(),
		);
	});
});

describe("withImplied", () => {
	it("adds what each permission includes, all the way down", () => {
		expect([...withImplied(["resident.write"])].sort()).toEqual([
			"resident.read",
			"resident.sensitive",
			"resident.write",
		]);
		expect([...withImplied(["resident.sensitive"])].sort()).toEqual([
			"resident.read",
			"resident.sensitive",
		]);
	});

	it("leaves the others as they are", () => {
		expect([...withImplied(["audit.read", "resident.read"])].sort()).toEqual([
			"audit.read",
			"resident.read",
		]);
		expect(withImplied([]).size).toBe(0);
	});
});

describe("isIncluded", () => {
	it("is true only for what another ticked permission brings", () => {
		expect(isIncluded("resident.read", ["resident.write"])).toBe(true);
		expect(isIncluded("resident.write", ["resident.write"])).toBe(false);
		expect(isIncluded("resident.sensitive", ["resident.read"])).toBe(false);
	});
});

describe("can", () => {
	it("is false without a session", () => {
		expect(can(null, "audit.read")).toBe(false);
	});
});
