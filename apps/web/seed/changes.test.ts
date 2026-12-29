import { describe, expect, test } from "@rstest/core";
import type { ArrivalInput, FamilyInput } from "../src/api/generated/model";
import { changeDay, dayOfMonth, demoChanges, demoStays } from "./changes";
import type { SeedClient } from "./client";
import { recordChanges } from "./lock";
import { demoFamilies } from "./residents";

// The fewest that it works with, as the e2e seed has them.
const RTS = [
	"018f0000-0000-7000-8000-000000000001",
	"018f0000-0000-7000-8000-000000000002",
];
const families = demoFamilies(RTS, 6);
const changesOn = (today: string) => demoChanges(families, RTS, today);
const bodies = (today: string) =>
	changesOn(today).map(({ body }) => body((family) => `read ${family}`));

describe("the day of a demo change", () => {
	test("is in this month, and never after today", () => {
		expect(dayOfMonth("2026-12-29", 5)).toBe("2026-12-05");
		expect(dayOfMonth("2026-12-05", 5)).toBe("2026-12-05");
		expect(dayOfMonth("2026-12-03", 5)).toBe("2026-12-03");
		expect(dayOfMonth("2027-02-01", 20)).toBe("2027-02-01");
	});
});

describe("the day the demo changes go up to", () => {
	const day = (now: string, first: string) => changeDay(new Date(now), first);

	test("is the Village's day of the server's clock", () => {
		expect(day("2026-12-29T03:00:00Z", "2026-12-01")).toBe("2026-12-29");
		// 00:30 in the Village, on the second.
		expect(day("2026-12-01T17:30:00Z", "2026-12-01")).toBe("2026-12-02");
	});

	test("stays in the first month, also when that is over", () => {
		// Midnight at the end of the month, after the server chose it.
		expect(day("2026-12-31T17:00:00Z", "2026-12-01")).toBe("2026-12-31");
		expect(day("2027-03-03T03:00:00Z", "2027-02-01")).toBe("2027-02-28");
	});
});

test("changes are dated by the server, whatever the clock here says", async () => {
	const days: string[] = [];
	// An Installation whose clock stands at the end of its first month, long
	// before today here.
	const api = {
		getWithDate: async () => ({
			body: { locked: true, first_month: "2020-01-01" },
			date: new Date("2020-01-31T17:00:00Z"),
		}),
		find: async () => null,
		get: async () => ({ updated_at: "" }),
		post: async (_path: string, body: object) => {
			const header = "header" in body ? body.header : null;
			const stay = "arrived_on" in body ? body.arrived_on : null;
			const happened = header as { happened_on: string } | null;
			days.push(happened?.happened_on ?? String(stay ?? ""));
			return { voided: false };
		},
	};
	await recordChanges(api as unknown as SeedClient, families, RTS);
	const dated = days.filter(Boolean);
	expect(dated).toHaveLength(10);
	for (const day of dated) expect(day).toMatch(/^2020-01-/);
});

describe("demo changes", () => {
	test("are of every kind, with one to void", () => {
		const paths = changesOn("2026-12-29").map(({ path }) =>
			path.split("/").at(-1),
		);
		expect(new Set(paths)).toEqual(
			new Set([
				"arrivals",
				"births",
				"deaths",
				"moves",
				"departures",
				"regroups",
			]),
		);
		const targets = bodies("2026-12-29").flatMap((body) =>
			"target" in body ? Object.keys(body.target) : [],
		);
		expect(targets).toEqual(["new", "existing"]);
		const voided = changesOn("2026-12-29").filter(({ voided }) => voided);
		expect(voided).toHaveLength(1);
	});

	test("happen in the order they are recorded, this month until today", () => {
		for (const today of ["2026-12-01", "2026-12-06", "2026-12-31"]) {
			const days = bodies(today).map(({ header }) => header.happened_on);
			expect(days).toEqual([...days].sort());
			for (const day of days) {
				expect(day >= "2026-12-01" && day <= today, day).toBe(true);
			}
		}
		expect(
			new Set(bodies("2026-12-31").map((b) => b.header.happened_on)).size,
		).toBeGreaterThan(5);
	});

	test("have the same ids on every day, each its own", () => {
		const ids = changesOn("2026-12-29").map(({ id }) => id);
		expect(changesOn("2027-01-01").map(({ id }) => id)).toEqual(ids);
		expect(new Set(ids).size).toBe(ids.length);
		expect(bodies("2026-12-29").map(({ header }) => header.id)).toEqual(ids);
	});

	test("concern whom they are meant for, in either seed", () => {
		for (const [rts, count] of [
			[RTS, 6],
			[Array.from({ length: 16 }, (_, n) => `rt ${n}`), 60],
		] as const) {
			const own = demoFamilies([...rts], count);
			const everyone = own.flatMap(({ members }) => members);
			const of = (id: string) => everyone.find((member) => member.id === id);
			const grown = (id: string) => (of(id)?.birth_date ?? "9999") < "2006";
			const homeOf = (id: string) => own.find((family) => family.id === id);
			for (const { body } of demoChanges(own, [...rts], "2026-12-29")) {
				const input = body(() => "");
				if ("resident" in input) {
					expect(of(input.resident)?.relationship).toBe("parent");
				}
				if ("movers" in input) {
					for (const { resident } of input.movers) {
						expect(of(resident)?.relationship).toBe("child");
						expect(grown(resident)).toBe(true);
					}
				}
				if ("residents" in input) {
					expect(input.residents).toHaveLength(
						homeOf(input.family)?.members.length ?? 0,
					);
				}
				if ("families" in input) {
					const [moved] = input.families;
					expect(homeOf(moved?.family ?? "")?.rt_id).not.toBe(input.rt_id);
				}
			}
		}
	});

	test("ask only for the Families they read", () => {
		for (const { body, reads } of changesOn("2026-12-29")) {
			const asked: string[] = [];
			body((family) => {
				asked.push(family);
				return "";
			});
			expect([...asked].sort()).toEqual([...reads].sort());
		}
	});

	test("give newcomers numbers that nobody has, starting with 99", () => {
		const taken = numbersOf(demoFamilies(RTS, 60));
		const arrived = bodies("2026-12-29").flatMap((body) =>
			"family" in body && typeof body.family === "object" ? [body.family] : [],
		) as ArrivalInput["family"][];
		const added = numbersOf(
			arrived.flatMap((family) => ("new" in family ? [family.new] : [])),
		);
		expect(added.length).toBeGreaterThan(0);
		for (const number of added) expect(number).toMatch(/^99\d{14}$/);
		expect(new Set([...taken, ...added]).size).toBe(
			taken.length + added.length,
		);
	});
});

const numbersOf = (list: FamilyInput[]) =>
	list
		.flatMap(({ card_number, members }) => [
			card_number,
			...members.map(({ nik }) => nik),
		])
		.filter((number) => typeof number === "string");

test("demo stays are two: one is over and one is still here", () => {
	for (const today of ["2026-12-01", "2026-12-29"]) {
		const stays = demoStays(today);
		expect(stays.map(({ left_on }) => Boolean(left_on))).toEqual([true, false]);
		for (const { arrived_on, left_on, identity_number } of stays) {
			expect(arrived_on >= "2026-12-01" && arrived_on <= today).toBe(true);
			expect((left_on ?? today) >= arrived_on).toBe(true);
			expect((left_on ?? today) <= today).toBe(true);
			expect(identity_number).toMatch(/^99/);
		}
	}
});
