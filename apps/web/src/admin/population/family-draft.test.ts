import { describe, expect, it } from "@rstest/core";
import type { FamilyDraft, FamilyInput } from "@/api/generated/model";
import {
	draftFromImport,
	draftFromInput,
	emptyDraft,
	emptyMember,
	type FormDraft,
	filledIn,
	fillFromNik,
	inputFromDraft,
	type MemberDraft,
	resized,
	sameFamily,
} from "./family-draft";

const TODAY = "2026-11-25";
const RT = "3f0c7f56-6f0a-4a3f-9d0e-1f6f0d1f7a01";

// The spec's example Family, as staff type it.
function typed(): FormDraft {
	const draft = emptyDraft(RT);
	return {
		...draft,
		card_number: "9999990101200001",
		address: " Jl. Melati 7 ",
		members: [
			{
				...emptyMember("head"),
				nik: "9999 9912 0380 0001",
				name: "Sutrisno",
				sex: "male",
				birth_date: "12031980",
				birth_place: "Wonogiri",
				religion: "islam",
				education: "primary",
				occupation: "9",
				marital_status: "married",
				father_name: "Karto",
				mother_name: "Ngatmi",
				reads: "l",
				notes: "Pindah rumah",
			},
			{
				...emptyMember(),
				name: "Wagiyem",
				sex: "female",
				relationship: "wife",
				birth_date: "15/7/1983",
			},
		],
	};
}

describe("emptyDraft", () => {
	it("starts with a head and Indonesian citizenship", () => {
		const { members, updated_at } = emptyDraft(RT);
		expect(members).toHaveLength(1);
		expect(members[0]).toMatchObject({
			relationship: "head",
			citizenship: "wni",
			name: "",
		});
		expect(updated_at).toBeNull();
		expect(emptyMember()).toMatchObject({
			relationship: "",
			citizenship: "wni",
		});
	});

	it("makes up another id for every form", () => {
		expect(emptyDraft(RT).id).not.toBe(emptyDraft(RT).id);
	});

	it("makes up an id for every person, which every save sends", () => {
		const draft = { ...typed(), members: resized(typed().members, 4) };
		const ids = draft.members.map((member) => member.id);
		expect(new Set(ids).size).toBe(4);
		const renamed = {
			...draft,
			members: draft.members.map((member) => ({ ...member, name: "Siti" })),
		};
		for (const form of [draft, renamed]) {
			expect(inputFromDraft(form).input.members.map(({ id }) => id)).toEqual(
				ids,
			);
		}
	});
});

describe("inputFromDraft", () => {
	it("sends everything the User typed", () => {
		const draft = typed();
		const { input, errors } = inputFromDraft(draft);
		expect(errors).toEqual({});
		expect(input).toEqual({
			id: draft.id,
			updated_at: null,
			rt_id: RT,
			card_number: "9999990101200001",
			address: "Jl. Melati 7",
			members: [
				{
					id: draft.members[0]?.id,
					nik: "9999991203800001",
					name: "Sutrisno",
					sex: "male",
					relationship: "head",
					birth_date: "1980-03-12",
					birth_place: "Wonogiri",
					citizenship: "wni",
					religion: "islam",
					education: "primary",
					occupation: 9,
					marital_status: "married",
					reads: "l",
					father_name: "Karto",
					mother_name: "Ngatmi",
					notes: "Pindah rumah",
				},
				{
					id: draft.members[1]?.id,
					nik: null,
					name: "Wagiyem",
					sex: "female",
					relationship: "wife",
					birth_date: "1983-07-15",
					birth_place: null,
					citizenship: "wni",
					religion: null,
					education: null,
					occupation: null,
					marital_status: null,
					reads: null,
					father_name: null,
					mother_name: null,
					notes: null,
				},
			],
		} satisfies FamilyInput);
	});

	it("gives the same id on every call for one form", () => {
		const draft = typed();
		expect(inputFromDraft(draft).input.id).toBe(inputFromDraft(draft).input.id);
		expect(inputFromDraft({ ...draft, address: "Lain" }).input.id).toBe(
			draft.id,
		);
	});

	it("names each unreadable date and keeps what was typed", () => {
		const draft = typed();
		const members = draft.members.map((member, index) => ({
			...member,
			birth_date: ["31-02-1980", "29-02-1981"][index] ?? "",
		}));
		const { input, errors } = inputFromDraft({ ...draft, members });
		expect(errors).toEqual({
			"members.0.birth_date": "birth_date_unreadable",
			"members.1.birth_date": "birth_date_unreadable",
		});
		expect(input.members.map((member) => member.birth_date)).toEqual([
			"31-02-1980",
			"29-02-1981",
		]);
	});

	// The API answers these with a broken body or not at all by field.
	it("names what a member cannot be saved without", () => {
		const { errors } = inputFromDraft({
			...emptyDraft(RT),
			card_number: "99999901",
			members: [emptyMember("head"), { ...emptyMember(), nik: "999" }],
		});
		expect(errors).toEqual({
			card_number: "card_number_format",
			"members.0.name": "required",
			"members.0.sex": "required",
			"members.1.name": "required",
			"members.1.nik": "nik_format",
			"members.1.sex": "required",
			"members.1.relationship": "required",
		});
	});

	it("gives back what draftFromInput read", () => {
		const { input } = inputFromDraft(typed());
		const saved: FamilyInput = {
			...input,
			updated_at: "2026-11-25T01:02:03.456789Z",
			members: input.members.map((member, index) => ({
				...member,
				id: `00000000-0000-4000-8000-00000000000${index}`,
			})),
		};
		const draft = draftFromInput(saved);
		expect(draft.members[0]?.birth_date).toBe("12-03-1980");
		expect(inputFromDraft(draft)).toEqual({ input: saved, errors: {} });
	});
});

describe("fillFromNik", () => {
	const row = (change: object) => ({ ...emptyMember(), ...change });

	it("fills an empty birth date and sex", () => {
		expect(fillFromNik(row({ nik: "9999995507830002" }), TODAY)).toMatchObject({
			birth_date: "15-07-1983",
			sex: "female",
		});
	});

	it("leaves a typed 1926 alone where the NIK reads as 2026", () => {
		const old = row({
			nik: "9999991203260001",
			birth_date: "12-03-1926",
			sex: "male",
		});
		expect(fillFromNik(old, TODAY)).toBe(old);
	});

	it("leaves the row alone while the NIK says nothing", () => {
		const half = row({ nik: "99999912" });
		expect(fillFromNik(half, TODAY)).toBe(half);
	});

	it("takes back what a mistyped NIK filled in, and nothing else", () => {
		const mistyped = fillFromNik(row({ nik: "9999991303800001" }), TODAY);
		expect(mistyped.birth_date).toBe("13-03-1980");
		expect(
			fillFromNik({ ...mistyped, nik: "9999991203800001" }, TODAY).birth_date,
		).toBe("12-03-1980");
		expect(
			fillFromNik(
				{ ...mistyped, birth_date: "14-03-1980", nik: "9999991203800001" },
				TODAY,
			).birth_date,
		).toBe("14-03-1980");
	});

	it("takes it back as well when the NIK goes, or says nothing", () => {
		const read = fillFromNik(row({ nik: "9999991303800001" }), TODAY);
		for (const nik of ["", "99999913", "9999999913800001"]) {
			expect(fillFromNik({ ...read, nik }, TODAY)).toMatchObject({
				birth_date: "",
				sex: "",
				from_nik: {},
			});
		}
		const typed = { ...read, nik: "", birth_date: "14-03-1980" };
		expect(fillFromNik(typed, TODAY)).toMatchObject({
			birth_date: "14-03-1980",
			sex: "",
		});
	});
});

describe("filledIn", () => {
	it("is the same again once the User put everything back", () => {
		const draft = emptyDraft(RT);
		const [head] = draft.members;
		const chosen = { ...head, chose_citizenship: true } as MemberDraft;
		expect(filledIn({ ...draft, members: [chosen] })).toEqual(filledIn(draft));
		expect(
			filledIn({ ...draft, members: [{ ...chosen, name: "Siti" }] }),
		).not.toEqual(filledIn(draft));
	});
});

describe("resized", () => {
	const names = (members: { name: string }[]) => members.map((m) => m.name);
	const filled = (name: string) => ({ ...emptyMember(), name });

	it("adds and removes empty rows at the end", () => {
		const four = resized([filled("Sutrisno")], 4);
		expect(names(four)).toEqual(["Sutrisno", "", "", ""]);
		expect(names(resized(four, 2))).toEqual(["Sutrisno", ""]);
	});

	it("never removes a row that holds something", () => {
		const rows = [filled("Sutrisno"), filled("Wagiyem"), emptyMember()];
		expect(names(resized(rows, 1))).toEqual(["Sutrisno", "Wagiyem"]);
	});

	it("keeps one row, and no more than the API takes", () => {
		expect(resized([emptyMember("head")], 0)).toHaveLength(1);
		expect(resized([emptyMember("head")], 400)).toHaveLength(40);
	});
});

describe("after a lost answer", () => {
	it("knows its own Family by its content and its people", () => {
		const { input } = inputFromDraft(typed());
		const stored = { ...input, updated_at: "2026-11-25T01:02:03Z" };
		const change = (fields: object) => ({
			...input,
			members: input.members.map((member) => ({ ...member, ...fields })),
		});
		expect(sameFamily(stored, input)).toBe(true);
		expect(sameFamily(stored, change({ name: "Siti" }))).toBe(false);
		expect(sameFamily(stored, change({ id: RT }))).toBe(false);
		expect(sameFamily(stored, { ...input, address: null })).toBe(false);
		expect(
			sameFamily(stored, { ...input, members: input.members.slice(1) }),
		).toBe(false);
	});
});

describe("draftFromImport", () => {
	const imported: FamilyDraft = {
		rt_id: RT,
		card_number: "999999010120001",
		address: "JL. MELATI 7",
		members: [
			{
				nik: "999999511178",
				name: "SUMINAH",
				sex: "female",
				relationship: "wife",
				birth_date: "1978-11-11",
				citizenship: "wni",
				occupation: 9,
			},
			{ name: "AGUS", birth_date: "31/02/1980" },
		],
	};

	it("fills the form with what the file holds", () => {
		const draft = draftFromImport(imported);
		expect(draft).toMatchObject({
			updated_at: null,
			rt_id: RT,
			// Too few digits, to be put right.
			card_number: "999999010120001",
			address: "JL. MELATI 7",
		});
		expect(draft.members[0]).toMatchObject({
			nik: "999999511178",
			name: "SUMINAH",
			birth_date: "11-11-1978",
			occupation: "9",
			recorded: false,
		});
	});

	it("leaves empty what the file does not say, and a wrong date as it is", () => {
		const { members } = draftFromImport(imported);
		expect(members[1]).toMatchObject({
			name: "AGUS",
			sex: "",
			relationship: "",
			citizenship: "",
			nik: "",
			birth_date: "31/02/1980",
		});
	});

	it("makes up an id for the Family and each person", () => {
		const { id, members } = draftFromImport({ members: imported.members });
		expect(new Set([id, ...members.map((one) => one.id)]).size).toBe(3);
		expect(draftFromImport({ members: [] }).rt_id).toBe("");
	});
});
