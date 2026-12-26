import { useCallback, useRef, useState } from "react";
import {
	isNumber,
	type MemberDraft,
	typedNumber,
} from "@/admin/population/family-draft";
import type { LookupInput, LookupMatch } from "@/api/generated/model";
import { useLookupResidents } from "@/api/generated/population/population";
import { parseTypedDate } from "@/lib/typed-date";

// One thing to look for: a number, or a name with a birth date.
export type LookupQuery = Pick<
	LookupInput,
	"card_number" | "nik" | "name" | "birth_date"
>;

// Each is null until it is complete.
export function cardQuery(cardNumber: string): LookupQuery | null {
	return isNumber(cardNumber) ? { card_number: typedNumber(cardNumber) } : null;
}

export function nikQuery(member: MemberDraft): LookupQuery | null {
	return isNumber(member.nik) ? { nik: typedNumber(member.nik) } : null;
}

export function nameQuery(member: MemberDraft): LookupQuery | null {
	const name = member.name.trim();
	const birthDate = parseTypedDate(member.birth_date);
	return name && birthDate ? { name, birth_date: birthDate } : null;
}

export interface Lookup {
	/** Asks which Families have it, once. */
	look: (query: LookupQuery | null, again?: boolean) => void;
	/** The Families found so far for exactly this. */
	found: (query: LookupQuery | null) => readonly LookupMatch[];
}

const NOTHING: readonly LookupMatch[] = [];

/**
 * Finds the Families that already have what a form holds, except the Family
 * itself. An answer stays with what was asked, so it leaves the screen as soon
 * as the User changes the field.
 */
export function useLookup(family: string): Lookup {
	const [answers, setAnswers] = useState<
		Readonly<Record<string, readonly LookupMatch[]>>
	>({});
	const asked = useRef(new Set<string>());
	const { mutateAsync } = useLookupResidents({
		mutation: { networkMode: "always", gcTime: 0 },
	});

	const look = useCallback(
		async (query: LookupQuery | null, again = false) => {
			if (!query) return;
			const key = JSON.stringify(query);
			if (asked.current.has(key) && !again) return;
			asked.current.add(key);
			try {
				const { matches } = await mutateAsync({
					data: { ...query, except_family: family },
				});
				setAnswers((all) => ({ ...all, [key]: matches }));
			} catch {
				// Only a warning is lost: the save itself checks the numbers.
				asked.current.delete(key);
			}
		},
		[family, mutateAsync],
	);

	const found = useCallback(
		(query: LookupQuery | null) =>
			(query && answers[JSON.stringify(query)]) || NOTHING,
		[answers],
	);

	return { look, found };
}
