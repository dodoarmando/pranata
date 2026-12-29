import { describe, expect, it } from "@rstest/core";
import type { FamilyDetail, MemberDetail } from "@/api/generated/model";
import { NO_HEAD } from "./event-draft";
import { emptyDraft } from "./family-draft";
import {
	headless,
	moverOf,
	type RegroupDraft,
	regroupProblems,
	regroupTarget,
	toMovers,
} from "./regroup-draft";

const member = (
	id: string,
	relationship: MemberDetail["relationship"],
	state: MemberDetail["state"] = "active",
): MemberDetail => ({
	id,
	name: id,
	sex: "male",
	relationship,
	state,
	nik_mismatch: false,
	unknown_fields: [],
});

const family = (id: string, ...members: MemberDetail[]): FamilyDetail => ({
	id,
	members,
	place: { hamlet: "Mawar", hamlet_id: "h", rt: 1, rt_id: "rt" },
	updated_at: `token of ${id}`,
});

const A = family(
	"A",
	member("Sutrisno", "head"),
	member("Wagiyem", "wife"),
	member("Budi", "child"),
);
const B = family("B", member("Karto", "head"), member("Rini", "child"));

const draft = (change: Partial<RegroupDraft> = {}): RegroupDraft => ({
	movers: { Rini: "wife", Budi: "head" },
	card: { ...emptyDraft("rt"), id: "new" },
	newHeads: {},
	...change,
});

describe("toMovers", () => {
	it("puts the head first and the others as their cards have them", () => {
		expect(toMovers([B, A], draft().movers)).toEqual([
			{ resident: "Budi", relationship: "head" },
			{ resident: "Rini", relationship: "wife" },
		]);
	});

	it("leaves out whoever is not in one of the Families any more", () => {
		const left = family("A", member("Budi", "child", "left"));
		expect(toMovers([left, B], draft().movers)).toEqual([
			{ resident: "Rini", relationship: "wife" },
		]);
	});
});

describe("moverOf", () => {
	it("names whom the API means by their place among the movers", () => {
		const movers = toMovers([B, A], draft().movers);
		const name = (field: string) => moverOf(field, movers, [B, A]);
		expect(name("movers.0.nik")).toBe("NIK Budi");
		expect(name("movers.1.resident")).toBe("Rini");
		expect(name("movers.2.nik")).toBeNull();
		expect(name("movers")).toBeNull();
		expect(name("card_number")).toBeNull();
	});
});

describe("headless", () => {
	it("has every Family whose head goes while others stay", () => {
		expect(headless([A, B], { Budi: "head" })).toEqual([]);
		expect(headless([A, B], { Sutrisno: "parent", Karto: "head" })).toEqual([
			A,
			B,
		]);
	});
});

describe("regroupTarget", () => {
	it("is a new Family with its card, or one that is there as it was read", () => {
		const card = {
			...draft().card,
			card_number: "9900 0000 0000 0001",
			address: " Jl. Mawar ",
		};
		expect(regroupTarget(card, null)).toEqual({
			new: {
				id: "new",
				card_number: "9900000000000001",
				rt_id: "rt",
				address: "Jl. Mawar",
			},
		});
		expect(regroupTarget(card, B)).toEqual({
			existing: { family: "B", updated_at: "token of B" },
		});
	});
});

describe("regroupProblems", () => {
	const problems = (
		change: Partial<RegroupDraft>,
		target: FamilyDetail | null = null,
	) => regroupProblems([A, B], draft(change), target);

	it("finds nothing in a marriage", () => {
		expect(problems({})).toEqual({});
	});

	it("asks for somebody, for what they become and for the RT", () => {
		expect(problems({ movers: {}, card: emptyDraft("") })).toEqual({
			residents: "required",
			rt_id: "required",
		});
		expect(problems({ movers: { Budi: "head", Rini: "" } })).toEqual({
			"movers.Rini": "required",
		});
	});

	it("wants one head in a new Family, and in one that nobody is left in", () => {
		expect(problems({ movers: { Budi: "child" } })).toEqual({
			movers: "head_missing",
		});
		expect(problems({ movers: { Budi: "head", Rini: "head" } })).toEqual({
			movers: "head_twice",
		});
		const empty = family("C", member("Siti", "head", "died"));
		expect(problems({ movers: { Budi: "child" } }, empty)).toEqual({
			movers: "head_missing",
		});
	});

	it("wants none where there is one already", () => {
		const there = family("C", member("Siti", "head"));
		const free = { card: emptyDraft("") };
		expect(problems({ ...free, movers: { Budi: "child" } }, there)).toEqual({});
		expect(problems({ ...free, movers: { Budi: "head" } }, there)).toEqual({
			movers: "head_twice",
		});
	});

	it("asks who follows a head that goes", () => {
		expect(
			problems({ movers: { Sutrisno: "head" }, newHeads: { A: NO_HEAD } }),
		).toEqual({ "new_heads.0.head": "required" });
	});

	it("reads the number of the card", () => {
		const card = { ...emptyDraft("rt"), card_number: "99" };
		expect(problems({ card })).toEqual({ card_number: "card_number_format" });
	});
});
