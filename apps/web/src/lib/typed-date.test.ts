import { describe, expect, it } from "@rstest/core";
import { formatTypedDate, parseTypedDate } from "./typed-date";

describe("parseTypedDate", () => {
	it("reads day, month and year, with or without a separator", () => {
		for (const text of [
			"12031980",
			"12-03-1980",
			"12/3/1980",
			"12.03.1980",
			" 12-03-1980 ",
		]) {
			expect(parseTypedDate(text)).toBe("1980-03-12");
		}
		expect(parseTypedDate("29-02-1980")).toBe("1980-02-29");
	});

	it("refuses a date that does not exist, or half a year", () => {
		for (const text of [
			"31-02-1980",
			"29-02-1981",
			"00-03-1980",
			"12-13-1980",
			"12-03-80",
			"1203198",
			"1980-03-12",
			"12-031980",
			"",
		]) {
			expect(parseTypedDate(text)).toBeNull();
		}
	});
});

describe("formatTypedDate", () => {
	it("writes an ISO date as it is typed", () => {
		expect(formatTypedDate("1980-03-12")).toBe("12-03-1980");
	});
});
