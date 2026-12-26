import type { ReactNode } from "react";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { useHamletTerm } from "@/admin/population/place-picker";
import type {
	FamilyDetail,
	MemberDetail,
	Place,
	PopulationLists,
	Relationship,
	Sex,
} from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { ageOn } from "@/lib/age";
import { hamletLabel, rtLabel } from "@/lib/region-labels";
import { formatTypedDate } from "@/lib/typed-date";
import { cn } from "@/lib/utils";
import { toZonedInput } from "@/lib/village-time";

// For a value that a newer release wrote, before this one was put back.
const UNKNOWN = "Tidak dikenal di versi aplikasi ini";

/** The words of one list for a recorded value; `null` when there is none. */
export function wordsOf(
	list: readonly { value: string | number; label: string }[],
	value: string | number | null | undefined,
): string | null {
	if (value === null || value === undefined) return null;
	return list.find((choice) => choice.value === value)?.label ?? UNKNOWN;
}

type ListField =
	| "religion"
	| "education"
	| "occupation"
	| "marital_status"
	| "citizenship"
	| "reads";

/** The same for a field of a person, whom the API may not understand either. */
export function recordedWords(
	person: MemberDetail,
	field: ListField,
	lists: PopulationLists,
): string | null {
	return person.unknown_fields.includes(field)
		? UNKNOWN
		: wordsOf(lists[field], person[field]);
}

export const sexLetter = (sex: Sex) => (sex === "male" ? "L" : "P");

/** Today in the Village, "YYYY-MM-DD". */
export function useToday(): string {
	return toZonedInput(new Date().toISOString(), useTimeZone()).date;
}

/** "12-03-1980 (46 tahun)" */
export function bornText(birthDate: string, today: string): string {
	return `${formatTypedDate(birthDate)} (${ageOn(birthDate, today)} tahun)`;
}

/** Whose Family it is, or `null` when nobody leads it. */
export function headOf({ members }: FamilyDetail): string | null {
	const head = members.find(
		({ relationship, state }) => relationship === "head" && state === "active",
	);
	return head?.name ?? null;
}

/** "Anak di keluarga Sutrisno", or "Kepala Keluarga". */
export function relationText(
	relationship: Relationship,
	head: string | null | undefined,
	lists: PopulationLists,
): string {
	const words = wordsOf(lists.relationship, relationship) ?? "";
	if (relationship === "head") return words;
	return `${words} di keluarga ${head ?? "tanpa kepala"}`;
}

/**
 * "RT 003 RW 001, Dusun Mawar", or without RWs "RT 003 Dusun Mawar". Where it
 * is too long for its line, the Hamlet goes to the next one as a whole.
 */
export function PlaceName({ place }: Readonly<{ place: Place }>) {
	const term = useHamletTerm();
	const rt = rtLabel(place, term);
	if (!place.rw) return rt;
	return (
		<>
			<span className="inline-block">{rt},</span>{" "}
			<span className="inline-block">{hamletLabel(term, place.hamlet)}</span>
		</>
	);
}

/** For somebody who does not live in the Village any more. */
export function StateBadge({ state }: Readonly<{ state: string }>) {
	if (state === "active") return null;
	return (
		<Badge variant="secondary">
			{state === "died" ? "Meninggal" : "Pindah"}
		</Badge>
	);
}

/** What is recorded, field by field: a list of `Fact`s. */
export function Facts({
	className,
	children,
}: Readonly<{ className?: string; children: ReactNode }>) {
	return (
		<dl
			className={cn(
				"grid grid-cols-2 gap-x-4 gap-y-3 text-sm/relaxed md:gap-x-8",
				className,
			)}
		>
			{children}
		</dl>
	);
}

/** One field, which says so when nothing is recorded in it. */
export function Fact({
	label,
	children,
}: Readonly<{ label: string; children: ReactNode }>) {
	return (
		<div className="min-w-0">
			<dt className="text-muted-foreground">{label}</dt>
			<dd className="wrap-anywhere">
				{children ?? <span className="text-muted-foreground">Belum diisi</span>}
			</dd>
		</div>
	);
}
