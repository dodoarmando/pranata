import {
	emptyMember,
	type FieldErrors,
	type MemberDraft,
	type MemberField,
	type Returned,
	typedNumber,
} from "@/admin/population/family-draft";
import type { LookupMatch, MemberDetail } from "@/api/generated/model";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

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

// What a NIK says too, which is only a guess beside the record.
const OF_THE_NIK = ["birth_date", "sex"] as const;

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
	const known = {
		birth_date: recorded.birth_date ? formatTypedDate(recorded.birth_date) : "",
		sex: recorded.sex as string,
	};
	for (const field of OF_THE_NIK) {
		if (!member[field] || member[field] === member.from_nik[field]) {
			fill(field, known[field]);
		}
	}
	// The form starts with "wni", which nobody may have looked at.
	if (!member.chose_citizenship) {
		fill("citizenship", recorded.citizenship ?? "");
	}
	const { id: resident, name } = recorded;
	const nik = typedNumber(member.nik);
	return { ...member, ...filled, back: { resident, name, nik, filled, known } };
}

/**
 * What the record of someone who is back says of the birth date and the sex
 * when the User typed something else, and the field to say it at.
 */
export function recordedOtherwise({
	back,
	...member
}: MemberDraft): { field: "birth_date" | "sex"; text: string } | null {
	if (!back) return null;
	const { birth_date, sex } = back.known;
	const day = parseTypedDate(member.birth_date);
	const otherDay = birth_date && day && formatTypedDate(day) !== birth_date;
	const otherSex = member.sex && member.sex !== sex;
	if (!otherDay && !otherSex) return null;
	const said = [
		otherDay ? birth_date : null,
		otherSex ? (sex === "male" ? "laki-laki" : "perempuan") : null,
	].filter(Boolean);
	return {
		field: otherDay ? "birth_date" : "sex",
		text: `Di data lama: ${said.join(", ")}.`,
	};
}

/**
 * The row without what is recorded of someone, who it is not after all. What the
 * NIK says stands there again.
 */
export function notBack(member: MemberDraft): MemberDraft {
	if (!member.back) return member;
	const start = { ...emptyMember(), ...member.from_nik };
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
	if (!("from_nik" in fields)) {
		const { birth_date, sex } = member.from_nik;
		next.from_nik = {
			...(birth_date && !("birth_date" in fields) && { birth_date }),
			...(sex && !("sex" in fields) && { sex }),
		};
	}
	if (!next.back) return next;
	const filled = Object.fromEntries(
		Object.entries(next.back.filled).filter(
			([field, text]) => next[field as MemberField] === text,
		),
	);
	next.back = { ...next.back, filled };
	return typedNumber(next.nik) === next.back.nik ? next : notBack(next);
}
