import { describe, expect, it } from "@rstest/core";
import { ImportCode } from "@/api/generated/model";
import { importLabels } from "./import-labels";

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
		for (const [code, { refused, inForm }] of Object.entries(labels)) {
			expect(inForm ?? refused, code).toBeTruthy();
			// That is where the User is.
			if (inForm) expect(inForm).not.toContain("tekan Ketik");
		}
	});

	it("calls a Hamlet what the Village does", () => {
		expect(labels.hamlet_unknown.title).toBe("Nama banjar tidak dikenal");
		expect(JSON.stringify(labels)).not.toContain("dusun");
	});
});
