import { describe, expect, it } from "@rstest/core";
import type { StayDetail } from "@/api/generated/model";
import {
	draftFromStay,
	emptyStay,
	inputFromStay,
	type StayDraft,
	sameStay,
	stayErrors,
	stayInputOf,
} from "./stay-draft";

const TODAY = "2026-12-29";

const typed = (change: Partial<StayDraft> = {}): StayDraft => ({
	...emptyStay(),
	name: "Kim Minji",
	sex: "female",
	age: "34",
	host_name: "Karto",
	arrived_on: "03-02-2026",
	...change,
});

const wrong = (change: Partial<StayDraft>) => stayErrors(typed(change), TODAY);

const stored: StayDetail = {
	id: "s1",
	updated_at: "2026-12-01T00:00:00.123456Z",
	name: "Kim Minji",
	sex: "female",
	identity_number_masked: "M••••••78",
	birth_place: "Busan",
	birth_date: "1991-02-01",
	age: null,
	occupation: null,
	nationality: "wna",
	country_of_origin: "Korea Selatan",
	from: "Kota Sorek",
	purpose: null,
	host_name: "Karto",
	host_address: null,
	arrived_on: "2026-02-03",
	left_on: null,
	notes: null,
	voided: null,
};

describe("what is typed", () => {
	it("has an id of its own for each form", () => {
		expect(emptyStay().id).not.toBe(emptyStay().id);
		expect(emptyStay().updated_at).toBeNull();
	});

	it("becomes what the API takes, empty fields as null", () => {
		const draft = typed({
			identity_number: " m 1234 5678 ",
			from: "  Kota Sorek ",
			notes: "   ",
		});
		expect(inputFromStay(draft)).toEqual({
			id: draft.id,
			updated_at: null,
			name: "Kim Minji",
			sex: "female",
			identity_number: "M12345678",
			birth_place: null,
			birth_date: null,
			age: 34,
			occupation: null,
			nationality: "wni",
			country_of_origin: null,
			from: "Kota Sorek",
			purpose: null,
			host_name: "Karto",
			host_address: null,
			arrived_on: "2026-02-03",
			left_on: null,
			notes: null,
		});
	});

	it("keeps no country of somebody who is WNI after all", () => {
		const draft = typed({ nationality: "wni", country_of_origin: "Malaysia" });
		expect(inputFromStay(draft).country_of_origin).toBeNull();
	});
});

describe("what is wrong with it", () => {
	it("is nothing for a form with what the API needs", () => {
		expect(wrong({})).toEqual({});
		expect(wrong({ age: "", birth_date: "01-02-1991" })).toEqual({});
		expect(wrong({ age: "0" })).toEqual({});
	});

	it("names what is missing", () => {
		expect(stayErrors(emptyStay(), TODAY)).toEqual({
			name: "required",
			sex: "required",
			birth_date: "birth_date_or_age",
			host_name: "required",
			arrived_on: "required",
		});
		expect(wrong({ nationality: "wna" })).toEqual({
			country_of_origin: "required",
		});
	});

	it("takes a birth date or an age, not both", () => {
		expect(wrong({ birth_date: "01-02-1991" })).toEqual({
			birth_date: "birth_date_or_age",
		});
		expect(wrong({ age: "151" })).toEqual({ age: "invalid" });
		expect(wrong({ age: "tiga" })).toEqual({ age: "invalid" });
	});

	it("wants days in their order, and none after today", () => {
		const born = { age: "", birth_date: "04-02-2026" };
		expect(wrong(born)).toEqual({ arrived_on: "before_birth" });
		expect(wrong({ arrived_on: "30-12-2026" })).toEqual({
			arrived_on: "date_in_future",
		});
		expect(wrong({ arrived_on: "31-02-2026" })).toEqual({
			arrived_on: "date_unreadable",
		});
		expect(wrong({ left_on: "02-02-2026" })).toEqual({
			left_on: "left_before_arrival",
		});
		expect(wrong({ left_on: "03-02-2026" })).toEqual({});
		expect(wrong({ age: "", birth_date: "30-12-2026" })).toEqual({
			birth_date: "birth_date_future",
		});
	});

	it("knows an identity number that cannot be one", () => {
		expect(wrong({ identity_number: "9901 0101 0190 0001" })).toEqual({});
		for (const identity_number of ["1234", "AB-12345", "9".repeat(21)]) {
			expect(wrong({ identity_number })).toEqual({
				identity_number: "identity_format",
			});
		}
	});
});

describe("what is stored", () => {
	it("fills in the form with the whole number, and goes back unchanged", () => {
		const input = stayInputOf(stored, "M12345678");
		const draft = draftFromStay(input);
		expect(draft).toMatchObject({
			identity_number: "M12345678",
			birth_date: "01-02-1991",
			age: "",
			arrived_on: "03-02-2026",
			left_on: "",
			updated_at: stored.updated_at,
		});
		expect(inputFromStay(draft)).toEqual(input);
	});

	it("is told from what was sent, whatever its token", () => {
		const input = stayInputOf(stored, "M12345678");
		expect(sameStay(input, { ...input, updated_at: null })).toBe(true);
		expect(sameStay(input, { ...input, identity_number: null })).toBe(false);
		expect(sameStay(input, { ...input, left_on: "2026-03-01" })).toBe(false);
	});
});
