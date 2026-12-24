import { describe, expect, it } from "@rstest/core";
import { officeStatus } from "./office-status";

const ZONE = "Asia/Jakarta";
const HOURS = [
	...[1, 2, 3, 4].map((day) => ({ day, opens: "08:00", closes: "15:00" })),
	{ day: 5, opens: "08:00", closes: "11:30" },
];
// 24 December 2026 is a Thursday; Jakarta is seven hours ahead of UTC.
const at = (iso: string) => officeStatus(HOURS, ZONE, new Date(iso));

describe("officeStatus", () => {
	it("is open from the opening minute until the closing one", () => {
		expect(at("2026-12-24T01:00:00Z")).toEqual({
			open: true,
			next: "sampai 15.00",
		});
		expect(at("2026-12-24T07:59:59Z")?.open).toBe(true);
		expect(at("2026-12-24T08:00:00Z")?.open).toBe(false);
	});

	it("says when a closed office opens again", () => {
		expect(at("2026-12-24T00:30:00Z")?.next).toBe("buka hari ini 08.00");
		expect(at("2026-12-22T09:00:00Z")?.next).toBe("buka besok 08.00");
		// Friday after closing: over the weekend to Monday.
		expect(at("2026-12-18T05:00:00Z")).toEqual({
			open: false,
			next: "buka Senin 08.00",
		});
	});

	it("is closed on a national holiday, and does not promise one", () => {
		// Thursday evening: tomorrow is Christmas, then the weekend.
		expect(at("2026-12-24T09:00:00Z")?.next).toBe("buka Senin 08.00");
		// Christmas and New Year's Day, both a Friday, at 09.00.
		for (const day of ["2026-12-25", "2027-01-01"]) {
			expect(at(`${day}T02:00:00Z`)).toEqual({
				open: false,
				next: "buka Senin 08.00",
			});
		}
	});

	it("reads the clock of the Village, not of the visitor", () => {
		// 08.30 on Thursday in Jayapura is still Wednesday in UTC.
		expect(
			officeStatus(HOURS, "Asia/Jayapura", new Date("2026-12-23T23:30:00Z")),
		).toEqual({ open: true, next: "sampai 15.00" });
	});

	it("names the day when the office opens once a week", () => {
		const weekly = [{ day: 4, opens: "08:00", closes: "09:00" }];
		expect(
			officeStatus(weekly, ZONE, new Date("2026-12-17T05:00:00Z"))?.next,
		).toBe("buka Kamis 08.00");
	});

	it("says nothing without hours", () => {
		expect(officeStatus([], ZONE, new Date())).toBeNull();
	});
});
