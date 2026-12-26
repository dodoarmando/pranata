import type { FamilyInput, MemberInput } from "@/api/generated/model";
import { readNik } from "@/lib/nik";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

// The most members the API takes in one Family.
export const MEMBERS_MAX = 40;

type MemberField = Exclude<keyof MemberInput, "id">;

// One row of the form: the API's fields as the texts that stand in it, dates
// day first. "" is not filled in.
export type MemberDraft = Record<MemberField, string> & {
	// Tells the rows apart while the User adds and removes them.
	key: string;
	// `null` for someone who is not recorded yet.
	id: string | null;
	// What the NIK filled in, which a corrected NIK may replace.
	from_nik: { birth_date?: string; sex?: string };
};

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
		key: crypto.randomUUID(),
		id: null,
		from_nik: {},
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

export function draftFromInput(input: FamilyInput): FormDraft {
	return {
		id: input.id,
		updated_at: input.updated_at ?? null,
		rt_id: input.rt_id,
		card_number: input.card_number ?? "",
		address: input.address ?? "",
		members: input.members.map((member) => {
			const draft = { ...emptyMember(), id: member.id ?? null };
			for (const field of FIELDS) draft[field] = String(member[field] ?? "");
			draft.birth_date = member.birth_date
				? formatTypedDate(member.birth_date)
				: "";
			return draft;
		}),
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
 * The row with the birth date and sex its NIK says, where the User typed
 * none; the same row when there is nothing to fill in. `today` is
 * "YYYY-MM-DD" in the Village.
 */
export function fillFromNik(member: MemberDraft, today: string): MemberDraft {
	const facts = readNik(typedNumber(member.nik), today);
	if (!facts) return member;
	const said = {
		birth_date: formatTypedDate(facts.birthDate),
		sex: facts.sex as string,
	};
	const filled: MemberDraft["from_nik"] = {};
	for (const field of ["birth_date", "sex"] as const) {
		const now = member[field];
		if (now === said[field]) continue;
		if (now === "" || now === member.from_nik[field]) {
			filled[field] = said[field];
		}
	}
	if (Object.keys(filled).length === 0) return member;
	return {
		...member,
		...filled,
		from_nik: { ...member.from_nik, ...filled },
	};
}

function isBlank(member: MemberDraft): boolean {
	return (
		member.id === null &&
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

/** Whether `stored` is what was sent as `sent`, whose new members have no id. */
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
				(!member.id || member.id === other.id) &&
				FIELDS.every(
					(field) => (member[field] ?? null) === (other[field] ?? null),
				)
			);
		})
	);
}

/** A save that may have reached the API without its answer reaching us. */
export interface Attempt {
	// The rows it sent, in order.
	keys: readonly string[];
	input: FamilyInput;
}

type Identity = Pick<MemberInput, "nik" | "name" | "birth_date">;

// In one Family the same name and birth date is the same person, also while
// the birth date is not known.
const SAME: ((one: Identity, other: Identity) => boolean)[] = [
	(one, other) => Boolean(one.nik) && one.nik === other.nik,
	(one, other) =>
		one.name.toLowerCase() === other.name.toLowerCase() &&
		(one.birth_date ?? null) === (other.birth_date ?? null),
];

/**
 * The rows, with the ids their people have in `stored`: someone recorded keeps
 * their record and its history. A row whose id is not stored any more, or that
 * never got one, is looked for by NIK and then by name and birth date, as it
 * stands and as each of `attempts` sent it. Only who is not found is new.
 */
export function settleIds(
	members: readonly MemberDraft[],
	attempts: readonly Attempt[],
	stored: readonly MemberInput[],
): MemberDraft[] {
	const free = new Map(stored.map((member) => [member.id, member]));
	const ids = members.map(({ id }) => (id && free.delete(id) ? id : null));
	const identities = members.map((member): Identity[] => [
		{
			nik: typedNumber(member.nik) || null,
			name: member.name.trim(),
			birth_date: parseTypedDate(member.birth_date),
		},
		...attempts.flatMap(({ keys, input }) => {
			const sent = input.members[keys.indexOf(member.key)];
			return sent ? [sent] : [];
		}),
	]);
	for (const same of SAME) {
		members.forEach((_, index) => {
			if (ids[index]) return;
			for (const [id, other] of free) {
				if (id && identities[index]?.some((one) => same(one, other))) {
					ids[index] = id;
					free.delete(id);
					return;
				}
			}
		});
	}
	return members.map((member, index) => {
		const id = ids[index] ?? null;
		return id === member.id ? member : { ...member, id };
	});
}
