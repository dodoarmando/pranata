import {
	type FieldErrors,
	type MemberDraft,
	typedNumber,
} from "@/admin/population/family-draft";
import type { LookupMatch, MemberDetail } from "@/api/generated/model";
import { formatTypedDate } from "@/lib/typed-date";

// People who arrive and lived here before: their NIK finds them, and the User
// says whether it is them (D-80).

/** Who the User knows to be back, by the NIK they were found by. */
export type Confirmed = Readonly<Record<string, string>>;

/**
 * Whom to send as returning, and the rows whose NIK belongs to somebody the
 * User has not said that of. `found` is who has a NIK, as far as it is known.
 */
export function returningIn(
	members: readonly Pick<MemberDraft, "nik">[],
	found: (nik: string) => readonly LookupMatch[],
	confirmed: Confirmed,
): { ids: string[]; errors: FieldErrors } {
	const ids: string[] = [];
	const errors: Record<string, string> = {};
	members.forEach((member, index) => {
		const nik = typedNumber(member.nik);
		for (const { resident } of found(nik)) {
			if (resident?.state === "died") {
				errors[`members.${index}.nik`] = "nik_of_dead";
			} else if (resident?.state === "left") {
				if (confirmed[nik] === resident.id) ids.push(resident.id);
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
 * The row with what is recorded of them where the User typed nothing. An
 * arrival writes every field, so what is not here would be lost.
 */
export function filledFrom(
	member: MemberDraft,
	recorded: MemberDetail,
): MemberDraft {
	const next = { ...member };
	for (const field of FIELDS) next[field] ||= String(recorded[field] ?? "");
	next.birth_date ||= recorded.birth_date
		? formatTypedDate(recorded.birth_date)
		: "";
	// The form starts with "wni", which nobody may have looked at.
	next.citizenship = recorded.citizenship ?? next.citizenship;
	return next;
}
