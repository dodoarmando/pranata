import type { FieldErrors } from "@/admin/population/family-draft";
import type {
	ChangeDetail,
	FamilyDetail,
	Relationship,
	ResidentId,
} from "@/api/generated/model";

/** Those who would live in one Family without one head. */
export interface Asked {
	family: FamilyDetail;
	people: { id: ResidentId; name: string }[];
}

/** What each of them is from now on, by their id. */
export type Answers = Readonly<Record<ResidentId, Relationship | "">>;

export const answerField = (id: ResidentId) => `relationships.${id}`;

/**
 * The people a void asks about, each with the Family they live in after it.
 * The change does not name those who are there already, and a Family's card not
 * those who return to it. `null` when somebody is in none of them any more.
 */
export function askedOf(
	{ people }: Pick<ChangeDetail, "people">,
	families: readonly FamilyDetail[],
	residentIds: readonly ResidentId[],
): Asked[] | null {
	const isAsked = ({ id }: { id: ResidentId }) => residentIds.includes(id);
	const asked = families.map((family) => {
		const goes = ({ id }: { id: ResidentId }) => {
			const before = people.find((person) => person.id === id)?.before;
			return before ? before.family !== family.id : false;
		};
		const here = family.members.filter((one) => isAsked(one) && !goes(one));
		const returning = people.filter(
			(one) =>
				isAsked(one) &&
				one.before?.family === family.id &&
				!here.some(({ id }) => id === one.id),
		);
		return {
			family,
			people: [...here, ...returning].map(({ id, name }) => ({ id, name })),
		};
	});
	const found = new Set(
		asked.flatMap((one) => one.people.map((person) => person.id)),
	);
	return residentIds.every((id) => found.has(id)) ? asked : null;
}

/** Everyone needs an answer, and each Family one head. */
export function relationshipProblems(
	asked: readonly Asked[],
	answers: Answers,
): FieldErrors {
	const errors: Record<string, string> = {};
	for (const { people } of asked) {
		const blank = people.filter(({ id }) => !answers[id]);
		for (const { id } of blank) errors[answerField(id)] = "required";
		if (blank.length > 0) continue;
		const [head, ...more] = people.filter(({ id }) => answers[id] === "head");
		const [first] = people;
		if (!head && first) errors[answerField(first.id)] = "head_missing";
		for (const { id } of more) errors[answerField(id)] = "head_twice";
	}
	return errors;
}

/** Whether what is stored is what was typed; the API trims it. */
export const sameReason = (typed: string, stored: string) =>
	typed.trim() === stored.trim();
