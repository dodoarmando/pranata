import { expect, it } from "@rstest/core";
import type { MonthLine } from "@/api/generated/model";
import {
	closableFrom,
	firstDayOf,
	inTheWayOf,
	monthName,
	monthStatus,
	sentDateProblem,
} from "./months";

const line = (change: Partial<MonthLine>): MonthLine => ({
	month: "2026-12-01",
	state: "open",
	ended: false,
	can: [],
	...change,
});

it("writes a month in full", () => {
	expect(monthName("2026-12-01")).toBe("Desember 2026");
	expect(monthName("2027-01-01")).toBe("Januari 2027");
});

it("says in words how far a month is", () => {
	const words = (change: Partial<MonthLine>) => monthStatus(line(change)).label;
	expect(words({})).toBe("Sedang berjalan");
	expect(words({ ended: true })).toBe("Belum ditutup");
	expect(words({ ended: true, state: "closed" })).toBe(
		"Sudah ditutup, belum dikirim",
	);
	expect(words({ ended: true, state: "sent", sent_on: "2027-01-05" })).toBe(
		"Terkirim 05-01-2027",
	);
});

// The print dialog has no room for the whole words on a phone.
it("has a short word for each state", () => {
	const short = (change: Partial<MonthLine>) => monthStatus(line(change)).short;
	expect(short({})).toBe("berjalan");
	expect(short({ ended: true })).toBe("belum ditutup");
	expect(short({ ended: true, state: "closed" })).toBe("belum dikirim");
	expect(short({ ended: true, state: "sent", sent_on: "2027-01-05" })).toBe(
		"terkirim",
	);
});

it("knows from which day a month can be closed", () => {
	expect(closableFrom("2026-11-01")).toBe("2026-12-01");
	expect(closableFrom("2026-12-01")).toBe("2027-01-01");
});

it("reads a month from an address, and nothing else", () => {
	expect(firstDayOf("2026-12")).toBe("2026-12-01");
	for (const other of ["2026-13", "2026-00", "26-1", "Desember", "2026-12-01"])
		expect(firstDayOf(other)).toBeNull();
});

it("names the earliest month that a month has to wait for", () => {
	const lines = [
		line({ month: "2027-03-01", ended: true }),
		line({ month: "2027-02-01", ended: true }),
		line({ month: "2027-01-01", ended: true, state: "closed" }),
		line({ month: "2026-12-01", ended: true, state: "sent" }),
	];
	expect(inTheWayOf("2027-03-01", lines)).toBe("2027-01-01");
	expect(inTheWayOf("2027-01-01", lines)).toBeNull();
});

it("takes a sending date after the month and not after today", () => {
	const problem = (text: string) =>
		sentDateProblem(text, "2026-12-01", "2027-01-09");
	expect(problem("01-01-2027")).toBeNull();
	expect(problem("09-01-2027")).toBeNull();
	expect(problem("31-12-2026")).toBe("sent_date_invalid");
	expect(problem("10-01-2027")).toBe("sent_date_invalid");
	expect(problem("31-02-2027")).toBe("date_unreadable");
	expect(problem(" ")).toBe("required");
});
