import { describe, expect, test } from "@rstest/core";
import {
	apbdes,
	dayFrom,
	documents,
	indeksDesa,
	rpjmdesPeriod,
} from "./content";

// Noon in the Village's zone on `day`.
const at = (day: string) => new Date(`${day}T12:00:00+07:00`);

describe("demo seed dates", () => {
	// The API's rules: a version is adopted in its fiscal year or the year
	// before, and versions are in date order. Nothing may lie in the future.
	test.each([
		"2027-01-01",
		"2027-01-02",
		"2027-01-03",
		"2027-08-14",
		"2027-12-31",
	])("APBDes adoption dates are valid on %s", (today) => {
		const years = apbdes(at(today));
		expect(years.map((entry) => entry.year)).toEqual([2026, 2027]);
		for (const entry of years) {
			const dates = entry.versions.map((version) => version.adoptedOn);
			expect(dates).toEqual([...dates].sort());
			for (const date of dates) {
				expect([entry.year - 1, entry.year]).toContain(
					Number(date.slice(0, 4)),
				);
				expect(date < today).toBe(true);
			}
		}
	});

	test.each([
		["2027-01-01", "2026-12-31"],
		["2027-08-14", "2027-08-13"],
		["2027-08-15", "2027-08-14"],
		["2027-12-01", "2027-08-14"],
	])("on %s the amendment is adopted on %s", (today, adopted) => {
		expect(apbdes(at(today))[1]?.versions[1]?.adoptedOn).toBe(adopted);
	});

	test("years follow the Village's calendar, not UTC", () => {
		// 01:00 on 1 January in Jakarta is still 31 December in UTC.
		const now = new Date("2026-12-31T18:00:00Z");
		expect(dayFrom(now, 0)).toBe("2027-01-01");
		expect(rpjmdesPeriod(now)).toEqual({ start: 2024, end: 2030 });
		expect(apbdes(now).map((entry) => entry.year)).toEqual([2026, 2027]);
		expect(indeksDesa(now).map((edition) => edition.year)).toEqual([
			2022, 2023, 2026, 2027,
		]);
		expect(documents(now).map((d) => [d.title, d.fiscalYear])).toEqual([
			["Peraturan Desa tentang RPJMDes 2024-2030", 2024],
			["Laporan Realisasi APBDes 2026", 2026],
			["APBDes 2027", 2027],
			["APBDes Perubahan 2027", 2027],
		]);
	});
});
