import { MONTHS } from "./audit-time";
import { zoneAbbreviation } from "./zone";

export { zoneAbbreviation };

// Times of an Event are typed and shown in the Village's time zone, one of
// the three Indonesian zones (none has daylight saving), and travel as UTC.

const WEEKDAYS = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];
const MINUTE_MS = 60_000;

interface ZonedParts {
	year: number;
	month: number;
	day: number;
	hour: number;
	minute: number;
}

function partsAt(ms: number, zone: string): ZonedParts {
	const formatted = new Intl.DateTimeFormat("en-GB", {
		timeZone: zone,
		year: "numeric",
		month: "numeric",
		day: "numeric",
		hour: "numeric",
		minute: "numeric",
		hourCycle: "h23",
	}).formatToParts(new Date(ms));
	const get = (type: string) =>
		Number(formatted.find((part) => part.type === type)?.value);
	return {
		year: get("year"),
		month: get("month"),
		day: get("day"),
		hour: get("hour"),
		minute: get("minute"),
	};
}

// Minutes the zone is ahead of UTC at that instant.
function offsetMinutes(ms: number, zone: string): number {
	const p = partsAt(ms, zone);
	const asUtc = Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute);
	return Math.round(
		(asUtc - Math.floor(ms / MINUTE_MS) * MINUTE_MS) / MINUTE_MS,
	);
}

const pad = (n: number) => String(n).padStart(2, "0");

// An instant as the `date` ("2026-11-25") and `time` ("23:30") inputs of the
// zone's clock.
export function toZonedInput(
	iso: string,
	zone: string,
): { date: string; time: string } {
	const p = partsAt(Date.parse(iso), zone);
	return {
		date: `${p.year}-${pad(p.month)}-${pad(p.day)}`,
		time: `${pad(p.hour)}:${pad(p.minute)}`,
	};
}

// The inverse: the zone's clock reading as an RFC 3339 UTC instant.
export function fromZonedInput(
	date: string,
	time: string,
	zone: string,
): string {
	const [year = 0, month = 1, day = 1] = date.split("-").map(Number);
	const [hour = 0, minute = 0] = time.split(":").map(Number);
	const wall = Date.UTC(year, month - 1, day, hour, minute);
	const ms = wall - offsetMinutes(wall, zone) * MINUTE_MS;
	return `${new Date(ms).toISOString().slice(0, 19)}Z`;
}

interface ClockInput {
	date: string;
	time: string;
}

// The end that keeps an event as long as it was when its start moves. All
// three are readings of the same clock, so no zone is needed. An input left
// blank, or an end that was before the start, stays as it is.
export function shiftEnd(
	from: ClockInput,
	to: ClockInput,
	end: ClockInput,
): ClockInput {
	const wall = ({ date, time }: ClockInput) => Date.parse(`${date}T${time}Z`);
	const length = wall(end) - wall(from);
	const moved = wall(to) + length;
	if (Number.isNaN(moved) || length < 0) return end;
	const iso = new Date(moved).toISOString();
	return { date: iso.slice(0, 10), time: iso.slice(11, 16) };
}

// Where a period of days lies relative to today in the zone, as the API
// decides it for the Announcements tabs.
export function periodEffect(
	startsOn: string,
	endsOn: string,
	zone: string,
	now: Date = new Date(),
): "upcoming" | "current" | "ended" {
	const today = toZonedInput(now.toISOString(), zone).date;
	if (today < startsOn) return "upcoming";
	return today > endsOn ? "ended" : "current";
}

function dayOf(date: string): { day: number; month: number; year: number } {
	const [year = 0, month = 1, day = 1] = date.split("-").map(Number);
	return { day, month, year };
}

// "12 Nov – 25 Nov 2026"; the year appears once when both days share it.
export function formatPeriod(startsOn: string, endsOn: string): string {
	const from = dayOf(startsOn);
	const to = dayOf(endsOn);
	const short = (d: typeof from) => `${d.day} ${MONTHS[d.month - 1]}`;
	return from.year === to.year
		? `${short(from)} – ${short(to)} ${to.year}`
		: `${short(from)} ${from.year} – ${short(to)} ${to.year}`;
}

function dayLabel(p: ZonedParts): string {
	const weekday = new Date(Date.UTC(p.year, p.month - 1, p.day)).getUTCDay();
	return `${WEEKDAYS[weekday]}, ${p.day} ${MONTHS[p.month - 1]} ${p.year}`;
}

const clock = (p: ZonedParts) => `${pad(p.hour)}.${pad(p.minute)}`;

// "Jum, 20 Nov 2026 · 08.00–11.00 WIB"; both days when it crosses midnight.
export function formatEventTime(
	startsAt: string,
	endsAt: string,
	zone: string,
): string {
	const from = partsAt(Date.parse(startsAt), zone);
	const to = partsAt(Date.parse(endsAt), zone);
	const abbreviation = zoneAbbreviation(zone);
	if (dayLabel(from) === dayLabel(to)) {
		return `${dayLabel(from)} · ${clock(from)}–${clock(to)} ${abbreviation}`;
	}
	return `${dayLabel(from)} ${clock(from)} – ${dayLabel(to)} ${clock(to)} ${abbreviation}`;
}
