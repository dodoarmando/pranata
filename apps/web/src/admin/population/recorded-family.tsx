import { Link } from "@tanstack/react-router";
import type { LookupMatch } from "@/api/generated/model";
import { rtLabel } from "@/lib/region-labels";

/** "tercatat di keluarga Sutrisno, RT 003 RW 001" */
export function recordedAt({ family }: LookupMatch, term: string): string {
	const whose = family.head_name
		? `keluarga ${family.head_name}`
		: "keluarga tanpa kepala";
	return `tercatat di ${whose}, ${rtLabel(family.place, term)}`;
}

/**
 * What is recorded of someone found by their NIK who does not live here any
 * more, where people arrive.
 */
export function recordedPast(
	{ family, resident }: LookupMatch,
	term: string,
): string {
	const whose = family.head_name ? `keluarga ${family.head_name}, ` : "";
	const who = `NIK: Milik ${resident?.name}, dulu di ${whose}${rtLabel(family.place, term)}, yang tercatat`;
	return resident?.state === "died"
		? `${who} meninggal. Kalau itu keliru, batalkan dulu catatan kematiannya.`
		: `${who} pindah. Orang yang sama?`;
}

/**
 * Opens a Family that was found, beside the form. It is no stop between two
 * fields, or the next row would be typed into a link: Alt+Enter opens it from
 * every field of the same person (`openRecorded`).
 */
export function RecordedLink({ match }: Readonly<{ match: LookupMatch }>) {
	return (
		<Link
			to="/admin/kependudukan/keluarga/$id"
			params={{ id: match.family.id }}
			target="_blank"
			rel="noopener"
			tabIndex={-1}
			data-recorded=""
			aria-keyshortcuts="Alt+Enter"
			title="Buka di tab baru (Alt+Enter)"
			className="font-medium whitespace-nowrap underline underline-offset-4"
		>
			Lihat keluarga itu
		</Link>
	);
}

/**
 * Opens the Family found for the row of the field `name`, or for the card's
 * number, if there is one. A person's row stands in three tables, and the first
 * one says what was found.
 */
export function openRecorded(form: HTMLFormElement, name: string): void {
	const row = /^members\.\d+/.exec(name)?.[0] ?? name;
	form
		.querySelector<HTMLAnchorElement>(
			`[data-recorded-scope="${row}"] a[data-recorded]`,
		)
		?.click();
}
