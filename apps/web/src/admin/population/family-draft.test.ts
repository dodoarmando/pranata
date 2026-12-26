import { describe, expect, it } from "@rstest/core";
import type { FamilyInput, MemberInput } from "@/api/generated/model";
import {
	draftFromInput,
	emptyDraft,
	emptyMember,
	type FormDraft,
	fillFromNik,
	inputFromDraft,
	resized,
	sameFamily,
	settleIds,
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
					id: null,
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
					id: null,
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
	const stored = (input: FamilyInput): FamilyInput => ({
		...input,
		updated_at: "2026-11-25T01:02:03Z",
		members: input.members.map(
			(member, index): MemberInput => ({
				...member,
				id: member.id ?? `00000000-0000-4000-8000-00000000000${index}`,
			}),
		),
	});

	it("knows its own Family by its content", () => {
		const { input } = inputFromDraft(typed());
		expect(sameFamily(stored(input), input)).toBe(true);
		const renamed = {
			...input,
			members: input.members.map((m) => ({ ...m, name: `${m.name}a` })),
		};
		expect(sameFamily(stored(input), renamed)).toBe(false);
		expect(sameFamily(stored(input), { ...input, address: null })).toBe(false);
		expect(
			sameFamily(stored(input), { ...input, members: input.members.slice(1) }),
		).toBe(false);
	});
});

describe("settleIds", () => {
	const person = (
		id: string,
		name: string,
		change: object = {},
	): MemberInput => ({
		id,
		name,
		sex: "male",
		relationship: "child",
		nik: null,
		birth_date: null,
		...change,
	});
	const row = (name: string, change: object = {}) => ({
		...emptyMember(),
		name,
		...change,
	});
	const ids = (members: { id: string | null }[]) => members.map((m) => m.id);

	it("leaves the rows alone whose ids are stored", () => {
		const rows = [row("Budi", { id: "b" }), row("Rini", { id: "r" })];
		const settled = settleIds(rows, [], [person("r", "X"), person("b", "Y")]);
		expect(settled).toEqual(rows);
		expect(settled[0]).toBe(rows[0]);
	});

	it("records someone again whom another User removed", () => {
		const rows = [row("Budi", { id: "b" }), row("Rini", { id: "gone" })];
		expect(ids(settleIds(rows, [], [person("b", "Budi")]))).toEqual([
			"b",
			null,
		]);
	});

	it("replaces an id that is gone by the one the person has now", () => {
		const rows = [row("Budi", { id: "b" }), row("Rini", { id: "gone" })];
		const stored = [person("b", "Budi"), person("new", "Rini")];
		expect(ids(settleIds(rows, [], stored))).toEqual(["b", "new"]);
	});

	it("finds people by NIK before name and birth date", () => {
		const nik = "9999991203800001";
		const rows = [
			row("Budi", { birth_date: "01-02-2010" }),
			row("Sutrisno", { nik: "9999 9912 0380 0001" }),
			row("RINI", { birth_date: "05062015" }),
		];
		const stored = [
			person("s", "Sutrisna", { nik }),
			person("r", "Rini", { birth_date: "2015-06-05" }),
			// Another day: somebody else.
			person("b", "Budi", { birth_date: "2010-02-02" }),
		];
		expect(ids(settleIds(rows, [], stored))).toEqual([null, "s", "r"]);
	});

	it("knows a corrected row by what an earlier attempt sent", () => {
		const rows = [row("Rini"), row("Sutrisno")];
		const [rini, corrected] = rows;
		const attempt = {
			keys: [corrected?.key ?? "", rini?.key ?? ""],
			input: {
				id: "f",
				rt_id: RT,
				members: [person("", "Sutrisna"), person("", "Rini")],
			},
		};
		const stored = [person("s", "Sutrisna"), person("r", "Rini")];
		expect(ids(settleIds(rows, [attempt], stored))).toEqual(["r", "s"]);
	});

	it("gives nobody's record to two rows", () => {
		const rows = [row("Budi"), row("Budi")];
		expect(ids(settleIds(rows, [], [person("b", "Budi")]))).toEqual([
			"b",
			null,
		]);
		expect(
			ids(
				settleIds(
					[row("Budi"), row("Budi", { id: "b" })],
					[],
					[person("b", "Budi")],
				),
			),
		).toEqual([null, "b"]);
	});
});
