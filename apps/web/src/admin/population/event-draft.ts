import type { FieldErrors } from "@/admin/population/family-draft";
import { monthName } from "@/admin/population/months";
import type {
	ChangeHeader,
	MemberDetail,
	MonthLine,
	NewHead,
	Relationship,
} from "@/api/generated/model";
import { parseTypedDate } from "@/lib/typed-date";

// What the forms of dated changes have in common. A draft lives in memory only
// (D-70).

export interface HeaderDraft {
	// Made up once per change, so that a repeated save makes one.
	id: string;
	// As it was typed, day first. Empty at first: most changes are typed later.
	date: string;
	correction: boolean;
}

export function emptyHeader(): HeaderDraft {
	return { id: crypto.randomUUID(), date: "", correction: false };
}

/** The header after a save: only once it is saved, the next is another change. */
export function headerAfter(header: HeaderDraft, saved: boolean): HeaderDraft {
	return saved ? { ...header, id: crypto.randomUUID() } : header;
}

/** What is sent, once `dateProblem` finds nothing. */
export function headerInput({
	id,
	date,
	correction,
}: HeaderDraft): ChangeHeader {
	return {
		id,
		happened_on: parseTypedDate(date) ?? "",
		record_correction: correction,
	};
}

/** The code of what is wrong with the date of a change. */
export function dateProblem(text: string, today: string): string | null {
	if (!text.trim()) return "required";
	const day = parseTypedDate(text);
	if (!day) return "date_unreadable";
	return day > today ? "event_date_future" : null;
}

/** Whether a change on `day` would be before one of them was born. */
function beforeBirth(
	day: string,
	people: readonly Pick<MemberDetail, "birth_date">[],
): boolean {
	return people.some(({ birth_date }) => birth_date && day < birth_date);
}

/** What is wrong with a header, for a change that happens to `people`. */
export function headerProblem(
	{ date }: Pick<HeaderDraft, "date">,
	today: string,
	people: readonly Pick<MemberDetail, "birth_date">[] = [],
): Record<string, string> {
	const day = parseTypedDate(date);
	const code =
		dateProblem(date, today) ??
		(day && beforeBirth(day, people) ? "before_birth" : null);
	return code ? { "header.happened_on": code } : {};
}

/**
 * Says in which month a change on `day` counts when that is not its own: this
 * one is closed or Sent, or lies before the first (D-81). `months` are the
 * months of the recap, and `first` is the first of them, which may still be to
 * come.
 */
export function countedLater(
	day: string,
	months: readonly MonthLine[],
	first: string,
	what: "Peristiwa" | "Perubahan" = "Peristiwa",
): string | null {
	const own = `${day.slice(0, 7)}-01`;
	const open = months
		.filter(({ state }) => state === "open")
		.map(({ month }) => month)
		.sort()[0];
	const counts = open ?? first;
	if (own >= counts) return null;
	const sameYear = own.slice(0, 4) === counts.slice(0, 4);
	const name = sameYear ? monthName(own).replace(/ \d+$/, "") : monthName(own);
	const state = months.find(({ month }) => month === own)?.state;
	const why =
		state === undefined
			? `Rekap baru dimulai bulan ${monthName(first)}.`
			: state === "sent"
				? `Laporan bulan ${name} sudah terkirim.`
				: `Bulan ${name} sudah ditutup.`;
	return `${why} ${what} ini dihitung di ${monthName(counts)}.`;
}

export const isActive = ({ state }: Pick<MemberDetail, "state">) =>
	state === "active";

/** Those who are still in the Family once `going` are not. */
export function staying(
	members: readonly MemberDetail[],
	going: readonly string[],
): MemberDetail[] {
	return members.filter(
		(member) => isActive(member) && !going.includes(member.id),
	);
}

/** Whether the head goes while others stay, so that one of them follows. */
export function asksNewHead(
	members: readonly MemberDetail[],
	going: readonly string[],
): boolean {
	const head = members.find(
		(member) => member.relationship === "head" && isActive(member),
	);
	return (
		head !== undefined &&
		going.includes(head.id) &&
		staying(members, going).length > 0
	);
}

export interface NewHeadDraft {
	head: string;
	/** What everyone else is to them, by their id. */
	relationships: Readonly<Record<string, Relationship | "">>;
}

export const NO_HEAD: NewHeadDraft = { head: "", relationships: {} };

/**
 * What the others are to a new head, where that is sure: the children of a
 * couple stay the children of the one who follows.
 */
export function followers(
	head: MemberDetail,
	others: readonly MemberDetail[],
): NewHeadDraft["relationships"] {
	const spouse =
		head.relationship === "wife" || head.relationship === "husband";
	return Object.fromEntries(
		others.map(({ id, relationship }) => [
			id,
			spouse && relationship === "child" ? "child" : "",
		]),
	);
}

/**
 * The new head as it is sent. `field` is what the API calls it in this form,
 * and `null` stands for a Family that needs none.
 */
export function newHeadInput(
	family: { id: string; updated_at: string; members: MemberDetail[] },
	going: readonly string[],
	draft: NewHeadDraft,
	field: string,
): { input: NewHead | null; errors: FieldErrors } {
	if (!asksNewHead(family.members, going)) return { input: null, errors: {} };
	const errors: Record<string, string> = {};
	const stay = staying(family.members, going);
	// Someone chosen before may go as well by now.
	const head = stay.some(({ id }) => id === draft.head) ? draft.head : "";
	if (!head) errors[`${field}.head`] = "required";
	const relationships = stay
		.filter(({ id }) => id !== head)
		.map(({ id }) => {
			const relationship = draft.relationships[id];
			if (head && !relationship) {
				errors[`${field}.relationships.${id}`] = "required";
			}
			return { resident: id, relationship: relationship as Relationship };
		});
	return {
		input: {
			family: family.id,
			updated_at: family.updated_at,
			head,
			relationships,
		},
		errors,
	};
}

interface ParentNames {
	father_name: string;
	mother_name: string;
}

/** Father and mother of a child of this Family: the head and who is married to them. */
export function parentsOf(members: readonly MemberDetail[]): ParentNames {
	const couple = members.filter(
		(member) =>
			isActive(member) &&
			["head", "wife", "husband"].includes(member.relationship),
	);
	const named = (sex: MemberDetail["sex"]) =>
		couple.find((member) => member.sex === sex)?.name ?? "";
	return { father_name: named("male"), mother_name: named("female") };
}

/**
 * A newborn with another relationship. Only a child of the head has the names of
 * the couple for its parents; what the User typed instead stays.
 */
export function withRelationship<
	Child extends ParentNames & { relationship: string },
>(child: Child, relationship: string, parents: ParentNames): Child {
	const [from, to]: [ParentNames, ParentNames] =
		relationship === "child"
			? [{ father_name: "", mother_name: "" }, parents]
			: [parents, { father_name: "", mother_name: "" }];
	const next = { ...child, relationship };
	for (const field of ["father_name", "mother_name"] as const) {
		if (next[field] === from[field]) next[field] = to[field];
	}
	return next;
}
