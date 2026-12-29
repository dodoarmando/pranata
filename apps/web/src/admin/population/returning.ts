import {
	emptyMember,
	type FieldErrors,
	type MemberDraft,
	type MemberField,
	type Returned,
	typedNumber,
} from "@/admin/population/family-draft";
import type { LookupMatch, MemberDetail } from "@/api/generated/model";
import { formatTypedDate } from "@/lib/typed-date";

// People who arrive and lived here before: their NIK finds them, and the User
// says whether it is them (D-80).

/**
 * Whom to send as returning, and the rows whose NIK belongs to somebody the
 * User has not said that of. `found` is who has a NIK, as far as it is known.
 */
export function returningIn(
	members: readonly Pick<MemberDraft, "nik" | "back">[],
	found: (nik: string) => readonly LookupMatch[],
): { ids: string[]; errors: FieldErrors } {
	const ids: string[] = [];
	const errors: Record<string, string> = {};
	members.forEach(({ nik, back }, index) => {
		for (const { resident } of found(typedNumber(nik))) {
			if (resident?.state === "died") {
				errors[`members.${index}.nik`] = "nik_of_dead";
			} else if (resident?.state === "left") {
				if (back?.resident === resident.id) ids.push(resident.id);
				else errors[`members.${index}.nik`] = "nik_left";
			}
		}
	});
	return { ids, errors };
}

const FIELDS = [
	"name",
	"sex",
	"birth_place",
	"religion",
	"education",
	"occupation",
	"marital_status",
	"father_name",
	"mother_name",
	"reads",
	"notes",
] as const;

/**
 * The row of someone who is back, with what is recorded of them where the User
 * typed nothing. An arrival writes every field, so what is not here would be
 * lost.
 */
export function filledFrom(
	member: MemberDraft,
	recorded: MemberDetail,
): MemberDraft {
	const filled: Returned["filled"] = {};
	const fill = (field: MemberField, text: string) => {
		if (text && text !== member[field]) filled[field] = text;
	};
	for (const field of FIELDS) {
		if (!member[field]) fill(field, String(recorded[field] ?? ""));
	}
	if (!member.birth_date && recorded.birth_date) {
		fill("birth_date", formatTypedDate(recorded.birth_date));
	}
	// The form starts with "wni", which nobody may have looked at.
	if (!member.chose_citizenship) {
		fill("citizenship", recorded.citizenship ?? "");
	}
	const { id: resident, name } = recorded;
	const nik = typedNumber(member.nik);
	return { ...member, ...filled, back: { resident, name, nik, filled } };
}

/** The row without what is recorded of someone, who it is not after all. */
export function notBack(member: MemberDraft): MemberDraft {
	if (!member.back) return member;
	const start = emptyMember();
	const emptied = Object.fromEntries(
		Object.keys(member.back.filled).map((field) => [
			field,
			start[field as MemberField],
		]),
	);
	return { ...member, ...emptied, back: null };
}

/**
 * The row once the User changed `fields` of it. What they typed is theirs, and
 * with another NIK it is somebody else.
 */
export function typedInto(
	member: MemberDraft,
	fields: Partial<MemberDraft>,
): MemberDraft {
	const next = { ...member, ...fields };
	if ("citizenship" in fields) next.chose_citizenship = true;
	if (!next.back) return next;
	const filled = Object.fromEntries(
		Object.entries(next.back.filled).filter(
			([field, text]) => next[field as MemberField] === text,
		),
	);
	next.back = { ...next.back, filled };
	return typedNumber(next.nik) === next.back.nik ? next : notBack(next);
}
