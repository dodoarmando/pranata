import { describe, expect, it } from "@rstest/core";
import type {
	ChangeDetail,
	FamilyDetail,
	MemberDetail,
	Standing,
} from "@/api/generated/model";
import { askedOf, relationshipProblems, sameReason } from "./void-draft";

const member = (id: string): MemberDetail => ({
	id,
	name: id,
	sex: "male",
	relationship: "other",
	state: "active",
	nik_mismatch: false,
	unknown_fields: [],
});

const family = (id: string, ...members: string[]): FamilyDetail => ({
	id,
	members: members.map(member),
	place: { hamlet: "Mawar", hamlet_id: "h", rt: 1, rt_id: "rt" },
	updated_at: `token of ${id}`,
});

const standing = (family: string): Standing => ({
	family,
	relationship: "other",
	state: "active",
});

type People = ChangeDetail["people"];
// Rini went from B to A.
const people: People = [
	{
		id: "Rini",
		name: "Rini",
		entry_voided: false,
		before: standing("B"),
		after: standing("A"),
	},
];

describe("askedOf", () => {
	it("asks of those who return with the Family they return to", () => {
		const [A, B] = [family("A", "Budi", "Rini"), family("B", "Karto")];
		expect(askedOf({ people }, [B], ["Rini", "Karto"])).toEqual([
			{
				family: B,
				people: [
					{ id: "Karto", name: "Karto" },
					{ id: "Rini", name: "Rini" },
				],
			},
		]);
		expect(askedOf({ people }, [A, B], ["Rini", "Budi", "Karto"])).toEqual([
			{ family: A, people: [{ id: "Budi", name: "Budi" }] },
			{
				family: B,
				people: [
					{ id: "Karto", name: "Karto" },
					{ id: "Rini", name: "Rini" },
				],
			},
		]);
	});

	it("is nothing when one of them is in none of the Families any more", () => {
		const A = family("A", "Budi");
		expect(askedOf({ people }, [A], ["Siti"])).toBeNull();
		expect(askedOf({ people }, [A], ["Budi", "Siti"])).toBeNull();
	});

	it("leaves out who is not asked about", () => {
		const A = family("A", "Budi", "Siti");
		expect(askedOf({ people }, [A], ["Budi"])).toEqual([
			{ family: A, people: [{ id: "Budi", name: "Budi" }] },
		]);
	});
});

describe("relationshipProblems", () => {
	const asked =
		askedOf({ people }, [family("B", "Karto")], ["Rini", "Karto"]) ?? [];

	it("wants an answer for everyone", () => {
		expect(relationshipProblems(asked, { Karto: "head" })).toEqual({
			"relationships.Rini": "required",
		});
	});

	it("wants one head in each Family", () => {
		expect(
			relationshipProblems(asked, { Karto: "parent", Rini: "child" }),
		).toEqual({ "relationships.Karto": "head_missing" });
		expect(
			relationshipProblems(asked, { Karto: "head", Rini: "head" }),
		).toEqual({ "relationships.Rini": "head_twice" });
		expect(
			relationshipProblems(asked, { Karto: "head", Rini: "child" }),
		).toEqual({});
	});
});

describe("sameReason", () => {
	it("does not mind the spaces around it", () => {
		expect(sameReason(" Salah catat\n", "Salah catat")).toBe(true);
		expect(sameReason("Salah catat", "Salah orang")).toBe(false);
	});
});
