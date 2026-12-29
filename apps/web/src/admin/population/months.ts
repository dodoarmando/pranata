import type { MonthLine } from "@/api/generated/model";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

const MONTH = new Intl.DateTimeFormat("id-ID", {
	month: "long",
	year: "numeric",
	timeZone: "UTC",
});

/** "Desember 2026" from the first day of a month, "2026-12-01". */
export function monthName(firstDay: string): string {
	return MONTH.format(new Date(`${firstDay}T00:00:00Z`));
}

/**
 * How far a month is (D-82). `short` where there is little room; `waits` when
 * somebody has to act on it.
 */
export function monthStatus(line: MonthLine): {
	label: string;
	short: string;
	waits: boolean;
} {
	switch (line.state) {
		case "open":
			return line.ended
				? { label: "Belum ditutup", short: "belum ditutup", waits: true }
				: { label: "Sedang berjalan", short: "berjalan", waits: false };
		case "closed":
			return {
				label: "Sudah ditutup, belum dikirim",
				short: "belum dikirim",
				waits: true,
			};
		case "sent":
			return {
				label: line.sent_on
					? `Terkirim ${formatTypedDate(line.sent_on)}`
					: "Terkirim",
				short: "terkirim",
				waits: false,
			};
	}
}

/** "2026-12", as a path names the month of the first day "2026-12-01". */
export const monthPath = (firstDay: string): string => firstDay.slice(0, 7);

/** The first day of the month that a path names, or `null` for none. */
export function firstDayOf(path: string): string | null {
	return /^\d{4}-(0[1-9]|1[0-2])$/.test(path) ? `${path}-01` : null;
}

/** The first day on which a month can be closed: the one after it. */
export function closableFrom(firstDay: string): string {
	const day = new Date(`${firstDay}T00:00:00Z`);
	day.setUTCMonth(day.getUTCMonth() + 1);
	return day.toISOString().slice(0, 10);
}

/** The earliest month before this one that is not Sent (D-82). */
export function inTheWayOf(
	firstDay: string,
	months: readonly MonthLine[],
): string | null {
	const earlier = months
		.filter(({ month, state }) => month < firstDay && state !== "sent")
		.map(({ month }) => month)
		.sort();
	return earlier[0] ?? null;
}

/** The code of what is wrong with the date a month was sent on (D-82). */
export function sentDateProblem(
	text: string,
	firstDay: string,
	today: string,
): string | null {
	if (!text.trim()) return "required";
	const day = parseTypedDate(text);
	if (!day) return "date_unreadable";
	return day < closableFrom(firstDay) || day > today
		? "sent_date_invalid"
		: null;
}
