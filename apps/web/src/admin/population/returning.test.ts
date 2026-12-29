import { describe, expect, it } from "@rstest/core";
import type { LookupMatch, MemberDetail } from "@/api/generated/model";
import { emptyMember } from "./family-draft";
import { filledFrom, returningIn } from "./returning";

const NIK = "9900000201090001";
const OTHER = "9900000201090002";

const match = (id: string, state: "active" | "left" | "died"): LookupMatch => ({
	kind: "nik",
	family: {
		id: "KK",
		place: { hamlet: "Mawar", hamlet_id: "h", rt: 1, rt_id: "rt" },
	},
	resident: { id, name: "Budi", state },
});

describe("returningIn", () => {
	const members = [
		{ ...emptyMember(), nik: NIK },
		{ ...emptyMember(), nik: OTHER },
	];
	const found = (nik: string) => (nik === NIK ? [match("Budi", "left")] : []);

	it("asks for everyone who left and is not confirmed", () => {
		expect(returningIn(members, found, {})).toEqual({
			ids: [],
			errors: { "members.0.nik": "nik_left" },
		});
	});

	it("sends whoever the User confirmed for the NIK that stands there now", () => {
		expect(returningIn(members, found, { [NIK]: "Budi" })).toEqual({
			ids: ["Budi"],
			errors: {},
		});
		// The confirmed NIK was typed over since.
		const retyped = members.slice(1);
		expect(returningIn(retyped, found, { [NIK]: "Budi" })).toEqual({
			ids: [],
			errors: {},
		});
	});

	it("never takes one of the dead", () => {
		const dead = () => [match("Budi", "died")];
		expect(
			returningIn(members.slice(0, 1), dead, { [NIK]: "Budi" }).errors,
		).toEqual({ "members.0.nik": "nik_of_dead" });
	});
});

describe("filledFrom", () => {
	const recorded: MemberDetail = {
		id: "Budi",
		name: "Budi",
		sex: "male",
		relationship: "child",
		state: "left",
		birth_date: "2009-01-02",
		birth_place: "Sorek",
		occupation: 3,
		citizenship: "wna",
		mother_name: "Wagiyem",
		nik_mismatch: false,
		unknown_fields: [],
	};

	it("fills in what the User left empty, and nothing else", () => {
		const typed = {
			...emptyMember(),
			nik: NIK,
			name: "Budi Santoso",
			relationship: "",
		};
		expect(filledFrom(typed, recorded)).toMatchObject({
			name: "Budi Santoso",
			nik: NIK,
			sex: "male",
			birth_date: "02-01-2009",
			birth_place: "Sorek",
			occupation: "3",
			mother_name: "Wagiyem",
			// They may be something else in this Family.
			relationship: "",
			// The form had it as "wni" before anybody looked at it.
			citizenship: "wna",
		});
	});
});
