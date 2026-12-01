import { describe, expect, it } from "@rstest/core";
import {
	DIMENSION_LABELS,
	formatScore,
	parseScore,
	STATUS_LABELS,
} from "./indeks-desa";

describe("parseScore", () => {
	it("reads an IDM score in ten-thousandths", () => {
		expect(parseScore("0,7142", "idm")).toBe(7142);
		expect(parseScore("1", "idm")).toBe(10000);
		expect(parseScore("0", "idm")).toBe(0);
	});

	it("reads an Indeks Desa score in hundredths", () => {
		expect(parseScore("72,48", "indeks_desa")).toBe(7248);
		expect(parseScore("72,5", "indeks_desa")).toBe(7250);
		expect(parseScore("100", "indeks_desa")).toBe(10000);
	});

	it("accepts a dot as the decimal sign", () => {
		expect(parseScore("72.48", "indeks_desa")).toBe(7248);
		expect(parseScore("0.7142", "idm")).toBe(7142);
	});

	it("rejects more decimals than the scale has", () => {
		expect(parseScore("72,485", "indeks_desa")).toBeNull();
		expect(parseScore("0,71425", "idm")).toBeNull();
	});

	it("rejects a score outside the scale", () => {
		expect(parseScore("1,2", "idm")).toBeNull();
		expect(parseScore("100,01", "indeks_desa")).toBeNull();
		expect(parseScore("-1", "idm")).toBeNull();
	});

	it("rejects anything that is not a number", () => {
		for (const text of ["", " ", "abc", "1,2,3", ",", "7 2", "1e2", "0x10"]) {
			expect(parseScore(text, "indeks_desa")).toBeNull();
		}
	});
});

describe("formatScore", () => {
	it("writes four decimals for IDM and two for Indeks Desa", () => {
		expect(formatScore(7142, "idm")).toBe("0,7142");
		expect(formatScore(7248, "indeks_desa")).toBe("72,48");
		expect(formatScore(10000, "indeks_desa")).toBe("100,00");
		expect(formatScore(5, "idm")).toBe("0,0005");
	});

	it("round-trips with parseScore", () => {
		const idm = parseScore("0,7142", "idm");
		const current = parseScore("72,48", "indeks_desa");
		expect(idm).not.toBeNull();
		expect(current).not.toBeNull();
		expect(formatScore(idm as number, "idm")).toBe("0,7142");
		expect(formatScore(current as number, "indeks_desa")).toBe("72,48");
	});
});

describe("labels", () => {
	it("names every status", () => {
		expect(STATUS_LABELS).toEqual({
			very_underdeveloped: "Sangat Tertinggal",
			underdeveloped: "Tertinggal",
			developing: "Berkembang",
			advanced: "Maju",
			independent: "Mandiri",
		});
	});

	it("names every dimension", () => {
		expect(DIMENSION_LABELS).toEqual({
			social_resilience: "Ketahanan Sosial",
			economic_resilience: "Ketahanan Ekonomi",
			environmental_resilience: "Ketahanan Lingkungan",
			basic_services: "Layanan Dasar",
			social: "Sosial",
			economy: "Ekonomi",
			environment: "Lingkungan",
			accessibility: "Aksesibilitas",
			governance: "Tata Kelola Pemerintahan",
		});
	});
});
