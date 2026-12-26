import { describe, expect, test } from "@rstest/core";
import { readNik } from "../src/lib/nik";
import { demoFamilies } from "./residents";

const RTS = [
	"018f0000-0000-7000-8000-000000000001",
	"018f0000-0000-7000-8000-000000000002",
	"018f0000-0000-7000-8000-000000000003",
];
const TODAY = "2026-12-01";
const UUID =
	/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

const families = demoFamilies(RTS, 200);
const members = families.flatMap((family) => family.members);

const age = (birthDate: string) => {
	const years = Number(TODAY.slice(0, 4)) - Number(birthDate.slice(0, 4));
	return TODAY.slice(5) < birthDate.slice(5) ? years - 1 : years;
};
const fits = (member: (typeof members)[number]) => {
	const facts = readNik(member.nik ?? "", TODAY);
	return facts?.birthDate === member.birth_date && facts?.sex === member.sex;
};

describe("demo residents", () => {
	test("are the same for the same input", () => {
		expect(demoFamilies(RTS, 200)).toEqual(families);
		expect(demoFamilies(RTS, 6)).toEqual(families.slice(0, 6));
	});

	test("live in the given RTs, in turn", () => {
		expect(families).toHaveLength(200);
		expect(families.slice(0, 4).map((family) => family.rt_id)).toEqual([
			...RTS,
			RTS[0],
		]);
	});

	test("have ids of their own, in the form of a UUID", () => {
		const ids = [
			...families.map((family) => family.id),
			...members.map((member) => member.id),
		];
		for (const id of ids) expect(id).toMatch(UUID);
		expect(new Set(ids).size).toBe(ids.length);
		// Another RT, another Family.
		expect(demoFamilies(RTS.slice(1), 1)[0]?.id).not.toBe(families[0]?.id);
	});

	test("have numbers that are unique, start with 99 and hold a date", () => {
		const numbers = [
			...families.map((family) => family.card_number),
			...members.map((member) => member.nik),
		].filter((number) => typeof number === "string");
		expect(new Set(numbers).size).toBe(numbers.length);
		for (const number of numbers) {
			expect(number.startsWith("99")).toBe(true);
			// Left to load/residents.sql.
			expect(number.startsWith("9998")).toBe(false);
			expect(readNik(number, TODAY), number).not.toBeNull();
		}
	});

	test("have one head each, and are from 0 to 90 years old", () => {
		for (const family of families) {
			expect(family.members.length).toBeGreaterThan(0);
			expect(
				family.members.filter((member) => member.relationship === "head"),
			).toHaveLength(1);
		}
		const ages = members.map((member) => age(member.birth_date ?? ""));
		expect(Math.min(...ages)).toBe(0);
		expect(Math.max(...ages)).toBeLessThanOrEqual(90);
		expect(Math.max(...ages)).toBeGreaterThan(75);
	});

	test("leave a few things to be done", () => {
		const few = (count: number, of: number) => {
			expect(count).toBeGreaterThan(0);
			expect(count).toBeLessThan(of / 10);
		};
		few(
			families.filter((family) => !family.card_number).length,
			families.length,
		);
		few(members.filter((member) => !member.nik).length, members.length);
		few(
			members.filter((member) => member.nik && !fits(member)).length,
			members.length,
		);
		// Six Families, as the e2e seed adds them, show some of it too.
		expect(demoFamilies(RTS, 6).some((family) => !family.card_number)).toBe(
			true,
		);
	});
});
