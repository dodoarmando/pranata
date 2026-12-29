import type { FieldErrors } from "@/admin/population/family-draft";
import type {
	Citizenship,
	Sex,
	StayDetail,
	StayInput,
} from "@/api/generated/model";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

// The form of a Temporary Stay (D-83) as it is typed, and what is sent of it.

export interface StayDraft {
	/** Made up once per form, so that a repeated save makes one stay. */
	id: string;
	updated_at: string | null;
	name: string;
	sex: Sex | "";
	identity_number: string;
	birth_place: string;
	/** Dates as staff type them. */
	birth_date: string;
	age: string;
	occupation: string;
	nationality: Citizenship;
	country_of_origin: string;
	from: string;
	purpose: string;
	host_name: string;
	host_address: string;
	arrived_on: string;
	left_on: string;
	notes: string;
}

export const emptyStay = (): StayDraft => ({
	id: crypto.randomUUID(),
	updated_at: null,
	name: "",
	sex: "",
	identity_number: "",
	birth_place: "",
	birth_date: "",
	age: "",
	occupation: "",
	nationality: "wni",
	country_of_origin: "",
	from: "",
	purpose: "",
	host_name: "",
	host_address: "",
	arrived_on: "",
	left_on: "",
	notes: "",
});

const AGE_MAX = 150;

/** As the API keeps it: without spaces, in capitals. */
const identityOf = (text: string) => text.replace(/\s/g, "").toUpperCase();

const ageOf = (text: string) =>
	/^\d{1,3}$/.test(text.trim()) ? Number(text) : null;

const words = (text: string) => text.trim() || null;

/** What is sent, once `stayErrors` finds nothing. */
export function inputFromStay(draft: StayDraft): StayInput {
	return {
		id: draft.id,
		updated_at: draft.updated_at,
		name: draft.name.trim(),
		sex: draft.sex || "male",
		identity_number: identityOf(draft.identity_number) || null,
		birth_place: words(draft.birth_place),
		birth_date: parseTypedDate(draft.birth_date),
		age: ageOf(draft.age),
		occupation: words(draft.occupation),
		nationality: draft.nationality,
		country_of_origin:
			draft.nationality === "wna" ? words(draft.country_of_origin) : null,
		from: words(draft.from),
		purpose: words(draft.purpose),
		host_name: draft.host_name.trim(),
		host_address: words(draft.host_address),
		arrived_on: parseTypedDate(draft.arrived_on) ?? "",
		left_on: parseTypedDate(draft.left_on),
		notes: words(draft.notes),
	};
}

const shownDate = (day: string | null | undefined) =>
	day ? formatTypedDate(day) : "";

export const draftFromStay = (stored: StayInput): StayDraft => ({
	id: stored.id,
	updated_at: stored.updated_at ?? null,
	name: stored.name,
	sex: stored.sex,
	identity_number: stored.identity_number ?? "",
	birth_place: stored.birth_place ?? "",
	birth_date: shownDate(stored.birth_date),
	age: stored.age?.toString() ?? "",
	occupation: stored.occupation ?? "",
	nationality: stored.nationality,
	country_of_origin: stored.country_of_origin ?? "",
	from: stored.from ?? "",
	purpose: stored.purpose ?? "",
	host_name: stored.host_name,
	host_address: stored.host_address ?? "",
	arrived_on: shownDate(stored.arrived_on),
	left_on: shownDate(stored.left_on),
	notes: stored.notes ?? "",
});

/**
 * What is stored, as it would be sent. A save replaces everything, so without
 * the whole number it would delete it: `number` is what `revealStay` tells.
 */
export function stayInputOf(
	{ identity_number_masked: _masked, voided: _voided, ...rest }: StayDetail,
	number: string | null,
): StayInput {
	return { ...rest, identity_number: number };
}

/** Whether what is `stored` is what was `sent`. */
export function sameStay(stored: StayInput, sent: StayInput): boolean {
	const { updated_at: _, ...fields } = sent;
	return (Object.keys(fields) as (keyof typeof fields)[]).every(
		(field) => (stored[field] ?? null) === (fields[field] ?? null),
	);
}

/** The code of what is wrong with a date of the stay itself. */
export function stayDateProblem(text: string, today: string): string | null {
	const day = parseTypedDate(text);
	if (!day) return "date_unreadable";
	return day > today ? "date_in_future" : null;
}

/** The same for when they left. */
export function leftProblem(
	text: string,
	arrivedOn: string | null,
	today: string,
): string | null {
	const problem = stayDateProblem(text, today);
	if (problem) return problem;
	const day = parseTypedDate(text);
	return day && arrivedOn && day < arrivedOn ? "left_before_arrival" : null;
}

function birthProblem(draft: StayDraft, today: string): string | null {
	const typed = draft.birth_date.trim();
	if (Boolean(typed) === Boolean(draft.age.trim())) return "birth_date_or_age";
	if (!typed) return null;
	const day = parseTypedDate(typed);
	if (!day) return "date_unreadable";
	return day > today ? "birth_date_future" : null;
}

function arrivalProblem(draft: StayDraft, today: string): string | null {
	if (!draft.arrived_on.trim()) return "required";
	const problem = stayDateProblem(draft.arrived_on, today);
	if (problem) return problem;
	const [born, arrived] = [draft.birth_date, draft.arrived_on].map(
		parseTypedDate,
	);
	return born && arrived && born <= today && arrived < born
		? "before_birth"
		: null;
}

function ageProblem(text: string): string | null {
	const age = ageOf(text);
	return text.trim() && (age === null || age > AGE_MAX) ? "invalid" : null;
}

/** What is wrong with each field, by the name the API has for it. */
export function stayErrors(draft: StayDraft, today: string): FieldErrors {
	const identity = identityOf(draft.identity_number);
	const problems: Partial<Record<keyof StayDraft, string | null>> = {
		name: draft.name.trim() ? null : "required",
		sex: draft.sex ? null : "required",
		identity_number:
			identity && !/^[0-9A-Z]{5,20}$/.test(identity) ? "identity_format" : null,
		birth_date: birthProblem(draft, today),
		age: ageProblem(draft.age),
		country_of_origin:
			draft.nationality === "wna" && !draft.country_of_origin.trim()
				? "required"
				: null,
		host_name: draft.host_name.trim() ? null : "required",
		arrived_on: arrivalProblem(draft, today),
		left_on: draft.left_on.trim()
			? leftProblem(draft.left_on, parseTypedDate(draft.arrived_on), today)
			: null,
	};
	return Object.fromEntries(
		Object.entries(problems).filter(([, code]) => code),
	) as FieldErrors;
}
