import type { OfficeHours } from "@/api/generated/model";

// ISO weekdays: 1 is Monday, 7 is Sunday.
export const DAY_LABELS: Record<number, string> = {
	1: "Senin",
	2: "Selasa",
	3: "Rabu",
	4: "Kamis",
	5: "Jumat",
	6: "Sabtu",
	7: "Minggu",
};

const DAYS = [1, 2, 3, 4, 5, 6, 7];
const CLOSED = "Tutup";

const dotted = (time: string) => time.replace(":", ".");

/**
 * Groups the week into runs of consecutive days with the same interval; days
 * without hours form "Tutup" runs. Used by the settings preview and the site.
 */
export function groupOfficeHours(
	hours: OfficeHours[],
): { days: string; hours: string }[] {
	const label = (day: number) => {
		const entry = hours.find((h) => h.day === day);
		return entry ? `${dotted(entry.opens)}–${dotted(entry.closes)}` : CLOSED;
	};
	const runs: { from: number; to: number; hours: string }[] = [];
	for (const day of DAYS) {
		const text = label(day);
		const last = runs[runs.length - 1];
		if (last && last.hours === text) last.to = day;
		else runs.push({ from: day, to: day, hours: text });
	}
	return runs.map(({ from, to, hours: text }) => ({
		days:
			from === to
				? (DAY_LABELS[from] as string)
				: `${DAY_LABELS[from]}–${DAY_LABELS[to]}`,
		hours: text,
	}));
}

/**
 * The open runs on one line ("Senin–Kamis 08.00–15.00, Jumat 08.00–11.00"),
 * for the site header; null when no day has hours.
 */
export function summariseOfficeHours(hours: OfficeHours[]): string | null {
	const open = groupOfficeHours(hours).filter((run) => run.hours !== CLOSED);
	return open.length > 0
		? open.map((run) => `${run.days} ${run.hours}`).join(", ")
		: null;
}
