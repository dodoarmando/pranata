import { describe, expect, it } from "@rstest/core";
import {
	clock,
	dayBlock,
	decimal,
	fileSize,
	longDate,
	period,
	weekday,
} from "./format";

describe("longDate", () => {
	it("an instant is dated in the Village's zone", () => {
		// 00:30 on 9 December in WIB.
		expect(longDate("2026-12-08T17:30:00Z", "Asia/Jakarta")).toBe(
			"9 Desember 2026",
		);
		expect(longDate("2026-12-08T17:30:00Z", "UTC")).toBe("8 Desember 2026");
	});

	it("a calendar day keeps its day in every zone", () => {
		expect(longDate("2026-01-10", "Asia/Jayapura")).toBe("10 Januari 2026");
		expect(longDate("2026-01-10", "Asia/Jakarta")).toBe("10 Januari 2026");
	});
});

describe("clock", () => {
	it("reads the zone's clock with its abbreviation", () => {
		expect(clock("2026-12-20T02:00:00Z", "Asia/Jakarta")).toBe("09.00 WIB");
		expect(clock("2026-12-20T02:00:00Z", "Asia/Makassar")).toBe("10.00 WITA");
		expect(clock("2026-12-20T15:05:00Z", "Asia/Jayapura")).toBe("00.05 WIT");
	});
});

describe("weekday", () => {
	it("names the day of the Village's zone", () => {
		// 00.30 on Wednesday in WIB is still Tuesday in UTC.
		expect(weekday("2026-12-08T17:30:00Z", "Asia/Jakarta")).toBe("Rabu");
		expect(weekday("2026-12-08T17:30:00Z", "UTC")).toBe("Selasa");
	});
});

describe("numbers", () => {
	it("decimal uses an Indonesian comma", () => {
		expect(decimal(18.4)).toBe("18,4");
		expect(decimal(14.56)).toBe("14,6");
		expect(decimal(1234)).toBe("1.234");
	});

	it("file sizes in KB or MB", () => {
		expect(fileSize(900)).toBe("1 KB");
		expect(fileSize(123_456)).toBe("123 KB");
		expect(fileSize(2_500_000)).toBe("2,5 MB");
	});
});

describe("period", () => {
	it("shows both days as long dates", () => {
		expect(period("2026-12-01", "2026-12-25")).toBe(
			"1 Desember 2026–25 Desember 2026",
		);
	});
});

describe("dayBlock", () => {
	it("gives the day and the short month in the zone", () => {
		// 00:30 on 9 December in WIB.
		expect(dayBlock("2026-12-08T17:30:00Z", "Asia/Jakarta")).toEqual({
			day: "9",
			month: "DES",
		});
		expect(dayBlock("2026-12-08T17:30:00Z", "UTC")).toEqual({
			day: "8",
			month: "DES",
		});
	});
});
