import { describe, expect, it } from "@rstest/core";
import { ImportCode } from "@/api/generated/model";
import { ABOUT_THE_FILE, importLabels } from "./import-labels";

const labels = importLabels("Banjar");

// Those that keep a Family from being taken over, as `ImportCode` in the API
// lists them.
const REFUSING: ImportCode[] = [
	"head_missing",
	"head_twice",
	"two_places",
	"rt_unknown",
	"rt_inactive",
	"hamlet_unknown",
	"hamlet_needed",
	"name_missing",
	"sex_unknown",
	"relationship_unknown",
	"too_many_members",
	"nik_recorded",
	"head_recorded",
	"person_twice",
	"family_twice",
	// Only when it is a name.
	"number_in_text",
	"text_too_long",
];

describe("importLabels", () => {
	it("has a sentence for every code of the contract", () => {
		expect(Object.keys(labels).sort()).toEqual(
			Object.values(ImportCode).sort(),
		);
		for (const [code, { title, refused, noted }] of Object.entries(labels)) {
			expect(title, code).toBeTruthy();
			expect(refused ?? noted, code).toBeTruthy();
		}
	});

	it("says what to do about every refused Family", () => {
		const refusing = Object.values(ImportCode).filter(
			(code) => labels[code].refused,
		);
		expect(refusing.sort()).toEqual([...REFUSING].sort());
	});

	it("says what became of everything that refuses nothing", () => {
		for (const code of Object.values(ImportCode)) {
			if (!REFUSING.includes(code)) expect(labels[code].noted).toBeTruthy();
		}
	});

	it("says in the family form what to do about each of them", () => {
		for (const code of Object.values(ImportCode)) {
			// No form is about a row that was not read, or about the whole file.
			if (ABOUT_THE_FILE.has(code)) continue;
			const { refused, inForm } = labels[code];
			expect(inForm ?? refused, code).toBeTruthy();
			// That is where the User is.
			if (inForm) expect(inForm).not.toContain("tekan Ketik");
		}
	});

	it("sends the User to look for a recorded head in every RT", () => {
		const { refused } = labels.head_recorded;
		expect(refused).toContain("RT lain");
		expect(refused).toContain("Keluarga atau Penduduk");
	});

	it("tells which lines are about the file and not about a Family", () => {
		expect([...ABOUT_THE_FILE].sort()).toEqual([
			"citizenship_assumed",
			"not_living_here",
		]);
	});

	it("calls a Hamlet what the Village does", () => {
		expect(labels.hamlet_needed.title).toBe("Berkas ini tidak menyebut banjar");
		expect(labels.hamlet_unknown.title).toBe("Nama banjar tidak dikenal");
		expect(JSON.stringify(labels)).not.toContain("dusun");
	});
});
