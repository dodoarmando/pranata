import { describe, expect, it } from "@rstest/core";
import type {
	ChangeDetail,
	ChangedPerson,
	Standing,
} from "@/api/generated/model";
import { marksOf, moversOf, namesOf } from "./change-words";

const standing = (change: Partial<Standing> = {}): Standing => ({
	family: "f1",
	relationship: "child",
	state: "active",
	...change,
});

const person = (
	name: string,
	before: Standing | null,
	after: Standing,
): ChangedPerson => ({ id: name, name, before, after, entry_voided: false });

const change = (
	kind: ChangeDetail["kind"],
	people: ChangedPerson[],
): Pick<ChangeDetail, "kind" | "people"> => ({ kind, people });

const names = (people: readonly ChangedPerson[]) =>
	people.map(({ name }) => name);

describe("moversOf", () => {
	it("leaves out those who only got another relationship", () => {
		const death = change("death", [
			person("Sutrisno", standing(), standing({ state: "died" })),
			person("Wagiyem", standing(), standing({ relationship: "head" })),
		]);
		expect(names(moversOf(death))).toEqual(["Sutrisno"]);
	});

	it("has whoever is new or goes to another Family", () => {
		expect(
			names(moversOf(change("birth", [person("Rini", null, standing())]))),
		).toEqual(["Rini"]);
		const regroup = change("regroup", [
			person("Budi", standing(), standing({ family: "f2" })),
			person("Wagiyem", standing(), standing()),
		]);
		expect(names(moversOf(regroup))).toEqual(["Budi"]);
	});

	it("has everyone of a Family that moved as a whole", () => {
		const move = change("move", [
			person("Budi", standing(), standing()),
			person("Rini", standing(), standing()),
		]);
		expect(names(moversOf(move))).toEqual(["Budi", "Rini"]);
	});
});

describe("namesOf", () => {
	const people = ["Budi", "Rini", "Karto", "Siti"].map((name) => ({ name }));

	it("names two and counts the others", () => {
		expect(namesOf(people.slice(0, 1))).toBe("Budi");
		expect(namesOf(people.slice(0, 2))).toBe("Budi, Rini");
		expect(namesOf(people)).toBe("Budi, Rini, dan 2 lainnya");
	});
});

describe("marksOf", () => {
	it("marks a correction and a voided change", () => {
		expect(marksOf({ record_correction: false, voided: null })).toEqual([]);
		expect(marksOf({ record_correction: true, voided: true })).toEqual([
			"Koreksi pencatatan",
			"Dibatalkan",
		]);
	});
});
