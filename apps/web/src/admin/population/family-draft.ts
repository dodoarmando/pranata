import type {
	DraftMember,
	FamilyDraft,
	FamilyInput,
	MemberInput,
} from "@/api/generated/model";
import { readNik } from "@/lib/nik";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

// The most members the API takes in one Family.
export const MEMBERS_MAX = 40;

export type MemberField = Exclude<keyof MemberInput, "id">;

// One row of the form: the API's fields as the texts that stand in it, dates
// day first. "" is not filled in.
export type MemberDraft = Record<MemberField, string> & {
	// Made up once per person, as the Family's is, and always sent: no save has
	// to guess who is who.
	id: string;
	// Whether they were recorded when the form was read.
	recorded: boolean;
	// What the NIK filled in, which a corrected NIK may replace.
	from_nik: { birth_date?: string; sex?: string };
	// Who they are, once the User knows them to be back.
	back: Returned | null;
	// Whether the User chose the citizenship, or it stands there from the start.
	chose_citizenship: boolean;
};

/** Someone who lived here before and arrives again (D-80). */
export interface Returned {
	resident: string;
	name: string;
	// The NIK that they were found by.
	nik: string;
	// What the row holds because it is recorded of them, and not typed over.
	filled: Partial<Record<MemberField, string>>;
	// What is recorded, as the row would show it, also where the User typed.
	known: { birth_date: string; sex: string };
}

export interface FormDraft {
	// Made up once per form, so that a repeated save makes one Family.
	id: string;
	// The token of the Family as it was read; `null` for a new one.
	updated_at: string | null;
	rt_id: string;
	card_number: string;
	address: string;
	members: MemberDraft[];
}

// The API's name of a field, such as "members.1.birth_date", and the code of
// what is wrong with it.
export type FieldErrors = Readonly<Record<string, string>>;

// Also every key a PUT has to hold: one left out would clear its field.
const EMPTY: Record<MemberField, string> = {
	nik: "",
	name: "",
	sex: "",
	birth_place: "",
	birth_date: "",
	religion: "",
	education: "",
	occupation: "",
	marital_status: "",
	relationship: "",
	citizenship: "wni",
	father_name: "",
	mother_name: "",
	reads: "",
	notes: "",
};

const FIELDS = Object.keys(EMPTY) as MemberField[];

export function emptyMember(relationship: "" | "head" = ""): MemberDraft {
	return {
		...EMPTY,
		relationship,
		id: crypto.randomUUID(),
		recorded: false,
		from_nik: {},
		back: null,
		chose_citizenship: false,
	};
}

export function emptyDraft(rtId: string): FormDraft {
	return {
		id: crypto.randomUUID(),
		updated_at: null,
		rt_id: rtId,
		card_number: "",
		address: "",
		members: [emptyMember("head")],
	};
}

/** What the User filled in, for the guard that asks before it is lost. */
export function filledIn({ members, ...draft }: FormDraft) {
	return {
		...draft,
		updated_at: null,
		members: members.map(({ chose_citizenship: _, ...member }) => member),
	};
}

// A row with what somebody's fields hold. A date that is none stays as it is.
function filledMember(from: MemberInput | DraftMember): MemberDraft {
	const draft = emptyMember();
	for (const field of FIELDS) draft[field] = String(from[field] ?? "");
	if (/^\d{4}-\d{2}-\d{2}$/.test(draft.birth_date)) {
		draft.birth_date = formatTypedDate(draft.birth_date);
	}
	return draft;
}

export function draftFromInput(input: FamilyInput): FormDraft {
	return {
		id: input.id,
		updated_at: input.updated_at ?? null,
		rt_id: input.rt_id,
		card_number: input.card_number ?? "",
		address: input.address ?? "",
		members: input.members.map((member) => {
			const draft = filledMember(member);
			if (member.id) {
				draft.id = member.id;
				draft.recorded = true;
			}
			return draft;
		}),
	};
}

/** A Family that an import could not take over, with what the file holds. */
export function draftFromImport(draft: FamilyDraft): FormDraft {
	return {
		id: crypto.randomUUID(),
		updated_at: null,
		rt_id: draft.rt_id ?? "",
		card_number: draft.card_number ?? "",
		address: draft.address ?? "",
		members: draft.members.map(filledMember),
	};
}

// A number as staff type or paste it, without the spaces, dots and dashes
// that group its digits.
export function typedNumber(text: string): string {
	return text.replace(/[\s.-]/g, "");
}

export function isNumber(text: string): boolean {
	return /^\d{16}$/.test(typedNumber(text));
}

/**
 * What the form sends, and what is wrong with it before it is sent. `input`
 * can be sent only when `errors` is empty: until then it holds a date that
 * cannot be read as it was typed.
 */
export function inputFromDraft(draft: FormDraft): {
	input: FamilyInput;
	errors: FieldErrors;
} {
	const errors: Record<string, string> = {};
	const number = (field: string, text: string, wrong: string) => {
		if (text.trim() && !isNumber(text)) errors[field] = wrong;
		return typedNumber(text) || null;
	};
	const members = draft.members.map((member, index): MemberInput => {
		const at = (field: MemberField) => `members.${index}.${field}`;
		const text = (field: MemberField) => member[field].trim() || null;
		// Without a sex or a relationship the API cannot read the body at all.
		for (const field of ["name", "sex", "relationship"] as const) {
			if (!text(field)) errors[at(field)] = "required";
		}
		const birthDate = text("birth_date");
		const day = parseTypedDate(birthDate ?? "");
		if (birthDate && !day) errors[at("birth_date")] = "birth_date_unreadable";
		return {
			id: member.id,
			nik: number(at("nik"), member.nik, "nik_format"),
			name: member.name.trim(),
			birth_date: day ?? birthDate,
			birth_place: text("birth_place"),
			occupation: member.occupation ? Number(member.occupation) : null,
			father_name: text("father_name"),
			mother_name: text("mother_name"),
			notes: text("notes"),
			// Their values are the lists' own.
			sex: member.sex as MemberInput["sex"],
			relationship: member.relationship as MemberInput["relationship"],
			citizenship: text("citizenship") as MemberInput["citizenship"],
			religion: text("religion") as MemberInput["religion"],
			education: text("education") as MemberInput["education"],
			marital_status: text("marital_status") as MemberInput["marital_status"],
			reads: text("reads") as MemberInput["reads"],
		};
	});
	return {
		input: {
			id: draft.id,
			updated_at: draft.updated_at,
			rt_id: draft.rt_id,
			card_number: number(
				"card_number",
				draft.card_number,
				"card_number_format",
			),
			address: draft.address.trim() || null,
			members,
		},
		errors,
	};
}

/**
 * The row with the birth date and sex its NIK says, where the User typed none,
 * and without what another NIK said before; the same row when nothing changes.
 * `today` is "YYYY-MM-DD" in the Village.
 */
export function fillFromNik(member: MemberDraft, today: string): MemberDraft {
	const facts = readNik(typedNumber(member.nik), today);
	const said = {
		birth_date: facts ? formatTypedDate(facts.birthDate) : "",
		sex: facts?.sex ?? "",
	};
	const next = { ...member, from_nik: { ...member.from_nik } };
	let changed = false;
	for (const field of ["birth_date", "sex"] as const) {
		const now = member[field];
		if (now === said[field]) continue;
		if (now === "" || now === member.from_nik[field]) {
			next[field] = said[field];
			if (said[field]) next.from_nik[field] = said[field];
			else delete next.from_nik[field];
			changed = true;
		}
	}
	return changed ? next : member;
}

function isBlank(member: MemberDraft): boolean {
	return (
		!member.recorded &&
		FIELDS.every((field) => !member[field].trim() || field === "citizenship")
	);
}

/** `count` rows, except that a row that holds something is never removed. */
export function resized(
	members: readonly MemberDraft[],
	count: number,
): MemberDraft[] {
	const next = [...members];
	while (next.length < Math.min(count, MEMBERS_MAX)) next.push(emptyMember());
	while (next.length > Math.max(count, 1)) {
		const last = next.at(-1);
		if (!last || !isBlank(last)) break;
		next.pop();
	}
	return next;
}

/** Whether `stored` is what was sent as `sent`. */
export function sameFamily(stored: FamilyInput, sent: FamilyInput): boolean {
	return (
		stored.rt_id === sent.rt_id &&
		(stored.card_number ?? null) === (sent.card_number ?? null) &&
		(stored.address ?? null) === (sent.address ?? null) &&
		stored.members.length === sent.members.length &&
		sent.members.every((member, index) => {
			const other = stored.members[index];
			return (
				other !== undefined &&
				member.id === other.id &&
				FIELDS.every(
					(field) => (member[field] ?? null) === (other[field] ?? null),
				)
			);
		})
	);
}
