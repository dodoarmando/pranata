import {
	asksNewHead,
	isActive,
	type NewHeadDraft,
	NO_HEAD,
	newHeadInput,
} from "@/admin/population/event-draft";
import {
	type FieldErrors,
	type FormDraft,
	isNumber,
	typedNumber,
} from "@/admin/population/family-draft";
import type {
	FamilyDetail,
	Mover,
	NewHead,
	RegroupTarget,
	Relationship,
} from "@/api/generated/model";

// Members of one or more Families who form a new one or join another (D-73).

export interface RegroupDraft {
	/** What everyone who goes becomes there, by their id. */
	movers: Readonly<Record<string, Relationship | "">>;
	/** The card of a new Family; its people are the movers. */
	card: Pick<FormDraft, "id" | "card_number" | "address" | "rt_id">;
	/** Who follows a head that goes, by the Family they leave. */
	newHeads: Readonly<Record<string, NewHeadDraft>>;
}

/** Whoever goes, as they are recorded: by Family, in the order of its card. */
export function goingFrom(
	{ members }: FamilyDetail,
	movers: RegroupDraft["movers"],
) {
	return members.filter((member) => isActive(member) && member.id in movers);
}

/** The movers as they are sent, the head of the new Family first. */
export function toMovers(
	sources: readonly FamilyDetail[],
	movers: RegroupDraft["movers"],
): Mover[] {
	const all = sources.flatMap((source) =>
		goingFrom(source, movers).map(({ id }) => ({
			resident: id,
			// Every one is chosen once `regroupProblems` finds nothing.
			relationship: movers[id] as Relationship,
		})),
	);
	const leads = (mover: Mover) => mover.relationship === "head";
	return [...all.filter(leads), ...all.filter((mover) => !leads(mover))];
}

/** Whom of `movers` an error is about, "movers.0.nik" as "NIK Budi". */
export function moverOf(
	field: string,
	movers: readonly Mover[],
	sources: readonly FamilyDetail[],
): string | null {
	const [, index, what] = /^movers\.(\d+)\.(\w+)$/.exec(field) ?? [];
	const id = movers[Number(index)]?.resident;
	const person = sources
		.flatMap(({ members }) => members)
		.find((member) => member.id === id);
	if (!person) return null;
	return what === "nik" ? `NIK ${person.name}` : person.name;
}

/** The Families whose head goes while others stay. */
export function headless(
	sources: readonly FamilyDetail[],
	movers: RegroupDraft["movers"],
): FamilyDetail[] {
	return sources.filter(({ members }) =>
		asksNewHead(members, Object.keys(movers)),
	);
}

/** The new heads as they are sent, and what is missing of them. */
export function newHeadsInput(
	sources: readonly FamilyDetail[],
	{ movers, newHeads }: RegroupDraft,
): { input: NewHead[]; errors: FieldErrors } {
	const all = headless(sources, movers).map((family, index) =>
		newHeadInput(
			family,
			Object.keys(movers),
			newHeads[family.id] ?? NO_HEAD,
			`new_heads.${index}`,
		),
	);
	return {
		input: all.flatMap(({ input }) => input ?? []),
		errors: Object.assign({}, ...all.map(({ errors }) => errors)),
	};
}

/** `target` is the Family they join; `null` for a new one. */
export function regroupTarget(
	card: RegroupDraft["card"],
	target: FamilyDetail | null,
): RegroupTarget {
	return target
		? { existing: { family: target.id, updated_at: target.updated_at } }
		: {
				new: {
					id: card.id,
					card_number: typedNumber(card.card_number) || null,
					rt_id: card.rt_id,
					address: card.address.trim() || null,
				},
			};
}

/** Whether one of the movers has to be the head there. */
export function needsHead(target: FamilyDetail | null): boolean {
	return !target?.members.some(
		(member) => isActive(member) && member.relationship === "head",
	);
}

/** What is wrong with the form before it is sent, besides its header. */
export function regroupProblems(
	sources: readonly FamilyDetail[],
	draft: RegroupDraft,
	target: FamilyDetail | null,
): FieldErrors {
	const errors: Record<string, string> = {};
	const movers = toMovers(sources, draft.movers);
	if (movers.length === 0) errors.residents = "required";
	for (const { resident, relationship } of movers) {
		if (!relationship) errors[`movers.${resident}`] = "required";
	}
	const heads = movers.filter(({ relationship }) => relationship === "head");
	if (heads.length > (needsHead(target) ? 1 : 0)) errors.movers = "head_twice";
	else if (
		Object.keys(errors).length === 0 &&
		heads.length === 0 &&
		needsHead(target)
	) {
		errors.movers = "head_missing";
	}
	const { card_number, rt_id } = draft.card;
	if (!target && !rt_id) errors.rt_id = "required";
	if (!target && card_number.trim() && !isNumber(card_number)) {
		errors.card_number = "card_number_format";
	}
	return { ...errors, ...newHeadsInput(sources, draft).errors };
}
