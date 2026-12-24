/** An RW or RT number as printed on letters: "001". */
export function unitNumber(n: number): string {
	return String(n).padStart(3, "0");
}

/** A Hamlet's display name: the Village's term, then the name. */
export function hamletLabel(term: string, name: string): string {
	return `${term} ${name}`;
}

/** The title of a Hamlet's head, e.g. "Kepala Banjar". */
export function headTitle(term: string): string {
	return `Kepala ${term}`;
}

/** A regency as printed in a header or address: "Kabupaten X" becomes "Kab. X"; "Kota X" stays. */
export function regencyLabel(regency: string): string {
	return regency.trim().replace(/^Kabupaten\s+/, "Kab. ");
}

/**
 * A Hamlet's name without the word the village calls its Hamlets, which the
 * site puts in front itself: "Dusun Mekar Sari" is stored as "Mekar Sari".
 */
export function withoutTerm(name: string, term: string): string {
	const trimmed = name.trim();
	const prefix = `${term.trim()} `;
	return trimmed.toLowerCase().startsWith(prefix.toLowerCase())
		? trimmed.slice(prefix.length).trim()
		: trimmed;
}
