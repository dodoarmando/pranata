import { expect, it } from "@rstest/core";
import type { MonthLine } from "@/api/generated/model";
import { monthName, monthStatus } from "./months";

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
