import { describe, expect, it } from "@rstest/core";
import { nikMismatch, readNik } from "./nik";

const read = (nik: string) => readNik(nik, "2026-11-25");

describe("readNik", () => {
	it("reads the birth date and the sex", () => {
		expect(read("9999991203800001")).toEqual({
			birthDate: "1980-03-12",
			sex: "male",
		});
		expect(read("9999995507830002")).toEqual({
			birthDate: "1983-07-15",
			sex: "female",
		});
	});

	it("takes this century up to today", () => {
		expect(read("9999992511260001")).toEqual({
			birthDate: "2026-11-25",
			sex: "male",
		});
		expect(read("9999992611260001")).toEqual({
			birthDate: "1926-11-26",
			sex: "male",
		});
	});

	it("says nothing without a real date", () => {
		expect(read("9999993102800001")).toBeNull();
		expect(read("9999990013800001")).toBeNull();
	});

	it("reads 29 February of year 00 as 2000", () => {
		expect(read("9999992902000001")?.birthDate).toBe("2000-02-29");
	});

	it("reads only 16 digits", () => {
		expect(read("")).toBeNull();
		expect(read("999999120380001")).toBeNull();
		expect(read("99999912038000011")).toBeNull();
		expect(read("99999912O3800001")).toBeNull();
	});
});

// The cases of `mismatch` in apps/api/src/population/numbers.rs.
describe("nikMismatch", () => {
	const MAN = "9999991203800001";
	const WOMAN = "9999995507830002";

	it("compares day, month, the year's last two digits and the sex", () => {
		for (const [birthDate, sex, dateDiffers, sexDiffers] of [
			["1980-03-12", "male", false, false],
			// A NIK cannot tell the century.
			["1880-03-12", "male", false, false],
			[null, "male", false, false],
			["1980-03-12", null, false, false],
			["1980-03-13", "male", true, false],
			["1980-04-12", "male", true, false],
			["1981-03-12", "male", true, false],
			["1980-03-12", "female", false, true],
		] as const) {
			expect(nikMismatch(MAN, birthDate, sex), `${birthDate} ${sex}`).toEqual({
				birthDate: dateDiffers,
				sex: sexDiffers,
			});
		}
	});

	it("compares a woman's day without the 40", () => {
		expect(nikMismatch(WOMAN, "1983-07-15", "female")).toEqual({
			birthDate: false,
			sex: false,
		});
	});

	it("does not warn about someone past 100", () => {
		expect(nikMismatch("9999991203260001", "1926-03-12", "male")).toEqual({
			birthDate: false,
			sex: false,
		});
	});

	it("says nothing about a number that is not complete", () => {
		expect(nikMismatch("99999912", "1980-03-13", "female")).toEqual({
			birthDate: false,
			sex: false,
		});
	});
});
