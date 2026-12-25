// Dates as staff type them, day first as on the family card, and as they
// travel, "YYYY-MM-DD".

// Eight digits, or day, month and year split by one separator used twice.
const TYPED = /^(?:(\d{2})(\d{2})(\d{4})|(\d{1,2})([-./])(\d{1,2})\5(\d{4}))$/;

// `null` when there is no such day in the calendar.
export function isoDate(
	year: number,
	month: number,
	day: number,
): string | null {
	const date = new Date(Date.UTC(year, month - 1, day));
	// `Date` rolls 31 February over into March instead of refusing it.
	const exists =
		date.getUTCFullYear() === year &&
		date.getUTCMonth() === month - 1 &&
		date.getUTCDate() === day;
	return exists ? date.toISOString().slice(0, 10) : null;
}

export function parseTypedDate(text: string): string | null {
	const parts = TYPED.exec(text.trim());
	if (!parts) return null;
	const day = Number(parts[1] ?? parts[4]);
	const month = Number(parts[2] ?? parts[6]);
	const year = Number(parts[3] ?? parts[7]);
	return isoDate(year, month, day);
}

// "12-03-1980".
export function formatTypedDate(iso: string): string {
	return iso.split("-").reverse().join("-");
}
