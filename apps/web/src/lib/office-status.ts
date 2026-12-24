import type { OfficeHours } from "@/api/generated/model";
import { DAY_LABELS } from "@/lib/office-hours";

export interface OfficeStatus {
	open: boolean;
	// "sampai 15.00" while open, "buka besok 08.00" while closed.
	next: string;
}

const dotted = (time: string) => time.slice(0, 5).replace(":", ".");

const ENGLISH_DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

// The ISO weekday and the "HH:MM" clock of an instant in a time zone.
function localTime(zone: string, now: Date): { day: number; clock: string } {
	const parts = new Intl.DateTimeFormat("en-GB", {
		timeZone: zone,
		weekday: "short",
		hour: "2-digit",
		minute: "2-digit",
		hourCycle: "h23",
	}).formatToParts(now);
	const part = (type: string) =>
		parts.find((one) => one.type === type)?.value ?? "";
	return {
		day: ENGLISH_DAYS.indexOf(part("weekday")) || 7,
		clock: `${part("hour")}:${part("minute")}`,
	};
}

/**
 * Whether the village office is open at an instant, and until or from when.
 * Null when no day has hours. Holidays are not known here, so the page shows
 * the regular hours next to it.
 */
export function officeStatus(
	hours: OfficeHours[],
	zone: string,
	now: Date,
): OfficeStatus | null {
	const { day, clock } = localTime(zone, now);
	const on = (weekday: number) => hours.find((entry) => entry.day === weekday);
	const today = on(day);
	if (today && clock >= today.opens && clock < today.closes) {
		return { open: true, next: `sampai ${dotted(today.closes)}` };
	}
	if (today && clock < today.opens) {
		return { open: false, next: `buka hari ini ${dotted(today.opens)}` };
	}
	for (let ahead = 1; ahead <= 7; ahead++) {
		const weekday = ((day - 1 + ahead) % 7) + 1;
		const entry = on(weekday);
		if (entry) {
			const when = ahead === 1 ? "besok" : DAY_LABELS[weekday];
			return { open: false, next: `buka ${when} ${dotted(entry.opens)}` };
		}
	}
	return null;
}
