import { describe, expect, it } from "@rstest/core";
import { formatDate, TENURE_KIND_LABELS, todayIn } from "./tenure-labels";

describe("tenure labels", () => {
	it("names every kind of Tenure", () => {
		expect(TENURE_KIND_LABELS).toEqual({
			definitive: "Definitif",
			appointee: "Pj.",
			acting: "Plt.",
		});
	});

	it("writes a date with the Indonesian month", () => {
		expect(formatDate("2021-06-01")).toBe("1 Jun 2021");
		expect(formatDate("2026-08-17")).toBe("17 Agu 2026");
		expect(formatDate("2024-12-31")).toBe("31 Des 2024");
	});

	it("keeps the date of a timestamp as written", () => {
		expect(formatDate("2021-06-01T00:00:00Z")).toBe("1 Jun 2021");
	});

	it("picks today in the Village's time zone", () => {
		// 18.00 UTC on the 24th is already the 25th in Jakarta.
		const now = new Date("2026-11-24T18:00:00Z");
		expect(todayIn("Asia/Jakarta", now)).toBe("2026-11-25");
		expect(todayIn("UTC", now)).toBe("2026-11-24");
	});
});
