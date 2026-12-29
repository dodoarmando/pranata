import { describe, expect, it } from "@rstest/core";
import type { LookupMatch, MemberDetail } from "@/api/generated/model";
import { emptyMember, fillFromNik } from "./family-draft";
import {
	filledFrom,
	notBack,
	recordedOtherwise,
	returningIn,
	typedInto,
} from "./returning";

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

const recorded: MemberDetail = {
	id: "Budi",
	name: "Budi",
	sex: "male",
	relationship: "child",
	state: "left",
	birth_date: "2009-01-02",
	birth_place: "Sorek",
	religion: "islam",
	occupation: 3,
	citizenship: "wna",
	mother_name: "Wagiyem",
	notes: "Dirawat neneknya",
	nik_mismatch: false,
	unknown_fields: [],
};

const typed = { ...emptyMember(), nik: NIK };

describe("returningIn", () => {
	const members = [typed, { ...emptyMember(), nik: OTHER }];
	const found = (nik: string) => (nik === NIK ? [match("Budi", "left")] : []);

	it("asks for everyone who left and is not confirmed", () => {
		expect(returningIn(members, found)).toEqual({
			ids: [],
			errors: { "members.0.nik": "nik_left" },
		});
	});

	it("sends whoever the User confirmed", () => {
		expect(returningIn([filledFrom(typed, recorded)], found)).toEqual({
			ids: ["Budi"],
			errors: {},
		});
	});

	it("never takes one of the dead", () => {
		const dead = () => [match("Budi", "died")];
		expect(returningIn([filledFrom(typed, recorded)], dead).errors).toEqual({
			"members.0.nik": "nik_of_dead",
		});
	});
});

describe("filledFrom", () => {
	it("fills in what the User left empty, and nothing else", () => {
		expect(
			filledFrom({ ...typed, name: "Budi Santoso" }, recorded),
		).toMatchObject({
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

	it("keeps a citizenship that the User chose", () => {
		const looked = typedInto(typed, { citizenship: "wna" });
		const chosen = typedInto(looked, { citizenship: "wni" });
		expect(filledFrom(chosen, recorded).citizenship).toBe("wni");
	});
});

describe("a birth date and sex that the NIK says otherwise", () => {
	// Recorded rightly, though the NIK says 02-01-2009 and a man.
	const other: MemberDetail = {
		...recorded,
		birth_date: "2009-03-04",
		sex: "female",
	};
	const read = fillFromNik(typed, "2026-11-25");
	const back = filledFrom(read, other);

	it("gives way to the record where nobody typed it", () => {
		expect(read).toMatchObject({ birth_date: "02-01-2009", sex: "male" });
		expect(back).toMatchObject({ birth_date: "04-03-2009", sex: "female" });
		expect(recordedOtherwise(back)).toBeNull();
		// Nor does the NIK win when the User leaves its field once more.
		expect(fillFromNik(back, "2026-11-25")).toBe(back);
	});

	it("stays as the NIK has it where nothing is recorded", () => {
		const unknown = { ...other, birth_date: null };
		expect(filledFrom(read, unknown).birth_date).toBe("02-01-2009");
	});

	it("stays as the User typed it, and the row says what is recorded", () => {
		const chosen = typedInto(read, { birth_date: "05-03-2009" });
		const kept = filledFrom(chosen, other);
		expect(kept).toMatchObject({ birth_date: "05-03-2009", sex: "female" });
		expect(recordedOtherwise(kept)).toEqual({
			field: "birth_date",
			text: "Di data lama: 04-03-2009.",
		});
		expect(
			recordedOtherwise(typedInto(kept, { birth_date: "04032009" })),
		).toBeNull();
		expect(recordedOtherwise(typedInto(kept, { sex: "male" }))).toEqual({
			field: "birth_date",
			text: "Di data lama: 04-03-2009, perempuan.",
		});
	});

	it("is the User's once they typed it, also the same again", () => {
		const again = ["02-01-200", "02-01-2009"].reduce(
			(row, birth_date) => typedInto(row, { birth_date }),
			read,
		);
		expect(filledFrom(again, other).birth_date).toBe("02-01-2009");
	});

	it("is what the NIK says again when it is not them", () => {
		expect(notBack(back)).toEqual(read);
	});
});

describe("a row whose NIK was another's", () => {
	const row = filledFrom({ ...typed, name: "Budi Santoso" }, recorded);

	it("loses what is recorded of them once the NIK changes", () => {
		expect(typedInto(row, { nik: OTHER })).toEqual({
			...typed,
			nik: OTHER,
			name: "Budi Santoso",
		});
	});

	it("keeps what the User typed over it, also the same again", () => {
		const changed = ["Pekanbaru", "Sore", "Sorek"].reduce(
			(row, birth_place) => typedInto(row, { birth_place }),
			typedInto(row, { mother_name: "Siti", citizenship: "wni" }),
		);
		expect(typedInto(changed, { nik: OTHER })).toMatchObject({
			birth_place: "Sorek",
			mother_name: "Siti",
			citizenship: "wni",
			religion: "",
			notes: "",
			back: null,
		});
	});

	it("stays theirs while the NIK only gets other spaces", () => {
		const spaced = "9900 0002 0109 0001";
		expect(typedInto(row, { nik: spaced })).toEqual({ ...row, nik: spaced });
	});

	it("loses them as well when the User says that it is not them", () => {
		expect(notBack(row)).toEqual({ ...typed, name: "Budi Santoso" });
	});
});
