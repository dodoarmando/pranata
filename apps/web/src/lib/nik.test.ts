import { describe, expect, it } from "@rstest/core";
import { readNik } from "./nik";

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
