import { describe, expect, it } from "@rstest/core";
import {
	formatEventTime,
	formatPeriod,
	fromZonedInput,
	periodEffect,
	shiftEnd,
	toZonedInput,
	zoneAbbreviation,
} from "./village-time";

describe("fromZonedInput", () => {
	it("reads a date and a time in the zone and answers in UTC", () => {
		expect(fromZonedInput("2026-11-25", "23:30", "Asia/Jayapura")).toBe(
			"2026-11-25T14:30:00Z",
		);
		expect(fromZonedInput("2026-11-25", "00:15", "Asia/Jakarta")).toBe(
			"2026-11-24T17:15:00Z",
		);
	});
});

describe("toZonedInput", () => {
	it("reverses fromZonedInput", () => {
		expect(toZonedInput("2026-11-25T14:30:00Z", "Asia/Jayapura")).toEqual({
			date: "2026-11-25",
			time: "23:30",
		});
		expect(toZonedInput("2026-11-24T17:15:00Z", "Asia/Jakarta")).toEqual({
			date: "2026-11-25",
			time: "00:15",
		});
	});
});

describe("zoneAbbreviation", () => {
	it("names the three Indonesian zones", () => {
		expect(zoneAbbreviation("Asia/Jakarta")).toBe("WIB");
		expect(zoneAbbreviation("Asia/Makassar")).toBe("WITA");
		expect(zoneAbbreviation("Asia/Jayapura")).toBe("WIT");
	});
});

describe("formatPeriod", () => {
	it("shows the year once when both days share it", () => {
		expect(formatPeriod("2026-11-12", "2026-11-25")).toBe(
			"12 Nov – 25 Nov 2026",
		);
	});

	it("shows both years otherwise", () => {
		expect(formatPeriod("2026-12-20", "2027-01-02")).toBe(
			"20 Des 2026 – 2 Jan 2027",
		);
	});
});

describe("formatEventTime", () => {
	it("shows the day, the hours and the zone", () => {
		expect(
			formatEventTime(
				"2026-11-20T01:00:00Z",
				"2026-11-20T04:00:00Z",
				"Asia/Jakarta",
			),
		).toBe("Jum, 20 Nov 2026 · 08.00–11.00 WIB");
	});

	it("shows both days when the Event spans midnight", () => {
		expect(
			formatEventTime(
				"2026-11-20T14:00:00Z",
				"2026-11-21T03:00:00Z",
				"Asia/Jakarta",
			),
		).toBe("Jum, 20 Nov 2026 21.00 – Sab, 21 Nov 2026 10.00 WIB");
	});
});

describe("periodEffect", () => {
	// 17.30 UTC on 20 Nov is already 21 Nov in Jakarta.
	const now = new Date("2026-11-20T17:30:00Z");

	it("reads today in the zone, ends included", () => {
		expect(periodEffect("2026-11-21", "2026-11-21", "Asia/Jakarta", now)).toBe(
			"current",
		);
		expect(periodEffect("2026-11-22", "2026-11-25", "Asia/Jakarta", now)).toBe(
			"upcoming",
		);
		expect(periodEffect("2026-11-10", "2026-11-20", "Asia/Jakarta", now)).toBe(
			"ended",
		);
	});
});

describe("shiftEnd", () => {
	const at = (date: string, time: string) => ({ date, time });

	it("keeps the length when the start moves", () => {
		expect(
			shiftEnd(
				at("2026-12-24", "08:00"),
				at("2027-01-31", "13:30"),
				at("2026-12-24", "10:00"),
			),
		).toEqual(at("2027-01-31", "15:30"));
		// Over midnight, and over the end of a month.
		expect(
			shiftEnd(
				at("2026-12-24", "20:00"),
				at("2026-12-31", "23:00"),
				at("2026-12-25", "01:00"),
			),
		).toEqual(at("2027-01-01", "04:00"));
	});

	it("leaves the end alone when there is nothing to keep", () => {
		const end = at("2026-12-24", "07:00");
		const start = at("2026-12-24", "08:00");
		expect(shiftEnd(start, at("2026-12-25", "08:00"), end)).toEqual(end);
		expect(shiftEnd(start, at("", "08:00"), at("2026-12-24", "10:00"))).toEqual(
			at("2026-12-24", "10:00"),
		);
	});
});
