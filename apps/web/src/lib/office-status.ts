import type { OfficeHours } from "@/api/generated/model";
import { DAY_LABELS } from "@/lib/office-hours";

// The national holidays that fall on the same day each year, month-day. The
// others move with the lunar calendars and come with a yearly decree, so the
// page says beside the hours that holidays are left out.
const FIXED_HOLIDAYS = new Set(["01-01", "05-01", "06-01", "08-17", "12-25"]);
const DAY_MS = 86_400_000;

export interface OfficeStatus {
	open: boolean;
	// "sampai 15.00" while open, "buka besok 08.00" while closed.
	next: string;
}

const dotted = (time: string) => time.slice(0, 5).replace(":", ".");

const ENGLISH_DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

// The ISO weekday, the "MM-DD" date and the "HH:MM" clock of an instant in a
// time zone.
function localTime(
	zone: string,
	now: Date,
): { day: number; date: string; clock: string } {
	const parts = new Intl.DateTimeFormat("en-GB", {
		timeZone: zone,
		weekday: "short",
		month: "2-digit",
		day: "2-digit",
		hour: "2-digit",
		minute: "2-digit",
		hourCycle: "h23",
	}).formatToParts(now);
	const part = (type: string) =>
		parts.find((one) => one.type === type)?.value ?? "";
	return {
		day: ENGLISH_DAYS.indexOf(part("weekday")) || 7,
		date: `${part("month")}-${part("day")}`,
		clock: `${part("hour")}:${part("minute")}`,
	};
}

/**
 * Whether the village office is open at an instant, and until or from when.
 * Null when no day has hours.
 */
export function officeStatus(
	hours: OfficeHours[],
	zone: string,
	now: Date,
): OfficeStatus | null {
	const { clock } = localTime(zone, now);
	// The hours of the day that is so many days ahead; none on a holiday.
	const on = (ahead: number) => {
		const at = localTime(zone, new Date(now.getTime() + ahead * DAY_MS));
		return FIXED_HOLIDAYS.has(at.date)
			? undefined
			: hours.find((entry) => entry.day === at.day);
	};
	const today = on(0);
	if (today && clock >= today.opens && clock < today.closes) {
		return { open: true, next: `sampai ${dotted(today.closes)}` };
	}
	if (today && clock < today.opens) {
		return { open: false, next: `buka hari ini ${dotted(today.opens)}` };
	}
	// Two weeks: an office open one day a week may have a holiday on it.
	for (let ahead = 1; ahead <= 14; ahead++) {
		const entry = on(ahead);
		if (entry) {
			const when = ahead === 1 ? "besok" : DAY_LABELS[entry.day];
			return { open: false, next: `buka ${when} ${dotted(entry.opens)}` };
		}
	}
	return null;
}
