import { describe, expect, it } from "@rstest/core";
import {
	DAY_LABELS,
	groupOfficeHours,
	summariseOfficeHours,
} from "./office-hours";

const open = (day: number, opens: string, closes: string) => ({
	day,
	opens,
	closes,
});

describe("groupOfficeHours", () => {
	it("merges consecutive days with the same interval", () => {
		expect(
			groupOfficeHours([
				open(1, "08:00", "15:00"),
				open(2, "08:00", "15:00"),
				open(3, "08:00", "15:00"),
				open(4, "08:00", "15:00"),
				open(5, "08:00", "11:00"),
			]),
		).toEqual([
			{ days: "Senin–Kamis", hours: "08.00–15.00" },
			{ days: "Jumat", hours: "08.00–11.00" },
			{ days: "Sabtu–Minggu", hours: "Tutup" },
		]);
	});

	it("says closed for a week with no hours", () => {
		expect(groupOfficeHours([])).toEqual([
			{ days: "Senin–Minggu", hours: "Tutup" },
		]);
	});

	it("does not merge across a closed day", () => {
		expect(
			groupOfficeHours([open(1, "08:00", "15:00"), open(3, "08:00", "15:00")]),
		).toEqual([
			{ days: "Senin", hours: "08.00–15.00" },
			{ days: "Selasa", hours: "Tutup" },
			{ days: "Rabu", hours: "08.00–15.00" },
			{ days: "Kamis–Minggu", hours: "Tutup" },
		]);
	});

	it("labels the days", () => {
		expect(DAY_LABELS[1]).toBe("Senin");
		expect(DAY_LABELS[7]).toBe("Minggu");
	});
});

describe("summariseOfficeHours", () => {
	it("lists the open runs on one line", () => {
		expect(
			summariseOfficeHours([
				open(1, "08:00", "15:00"),
				open(2, "08:00", "15:00"),
				open(3, "08:00", "15:00"),
				open(4, "08:00", "15:00"),
				open(5, "08:00", "11:00"),
			]),
		).toBe("Senin–Kamis 08.00–15.00, Jumat 08.00–11.00");
	});

	it("has nothing to say for a week with no hours", () => {
		expect(summariseOfficeHours([])).toBeNull();
	});
});
