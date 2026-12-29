import type {
	ChangeDetail,
	ChangedPerson,
	ChangeKind,
} from "@/api/generated/model";

// The words for recorded changes, the same as on a person's print (`prints.rs`).

export const CHANGE_LABELS: Readonly<Record<ChangeKind, string>> = {
	birth: "Kelahiran",
	death: "Kematian",
	arrival: "Kedatangan",
	departure: "Kepindahan",
	move: "Pindah RT",
	regroup: "Pindah keluarga",
};

/** What stands before the place of a person's event. */
export const PLACE_IS: Readonly<Record<ChangeKind, string>> = {
	birth: "Tinggal di ",
	death: "",
	arrival: "Dari ",
	departure: "Ke ",
	move: "Tinggal di ",
	regroup: "Tinggal di ",
};

/** What sets a change apart from an ordinary one. */
export function marksOf({
	record_correction,
	voided,
}: Readonly<{ record_correction: boolean; voided?: unknown }>): string[] {
	return [
		...(record_correction ? ["Koreksi pencatatan"] : []),
		...(voided ? ["Dibatalkan"] : []),
	];
}

/** Those it happened to, without those who only got another relationship. */
export function moversOf({
	kind,
	people,
}: Readonly<Pick<ChangeDetail, "kind" | "people">>): ChangedPerson[] {
	if (kind === "move") return people;
	return people.filter(
		({ before, after }) =>
			!before || before.family !== after.family || before.state !== after.state,
	);
}

const NAMED = 2;

/** "Budi, Rini, dan 2 lainnya" */
export function namesOf(people: readonly { name: string }[]): string {
	const names = people.slice(0, NAMED).map(({ name }) => name);
	const others = people.length - names.length;
	return [...names, ...(others > 0 ? [`dan ${others} lainnya`] : [])].join(
		", ",
	);
}
