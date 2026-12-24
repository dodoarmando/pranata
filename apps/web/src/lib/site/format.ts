import { zoneAbbreviation } from "@/lib/zone";

// Light formatters for the public pages: one Intl call each, so a page does
// not carry lib/village-time.ts and its admin helpers (D-08).

// "8 Desember 2026". An instant is dated in the Village's zone; a calendar
// day (`YYYY-MM-DD`) keeps its own day.
export function longDate(value: string, zone: string): string {
	return new Intl.DateTimeFormat("id-ID", {
		day: "numeric",
		month: "long",
		year: "numeric",
		timeZone: value.length === 10 ? "UTC" : zone,
	}).format(new Date(value));
}

// "09.00 WIB": the Village's clock at an instant.
export function clock(value: string, zone: string): string {
	const time = new Intl.DateTimeFormat("id-ID", {
		hour: "2-digit",
		minute: "2-digit",
		hourCycle: "h23",
		timeZone: zone,
	}).format(new Date(value));
	return `${time} ${zoneAbbreviation(zone)}`;
}

// "Minggu": the weekday of an instant in the Village's zone.
export function weekday(value: string, zone: string): string {
	return new Intl.DateTimeFormat("id-ID", {
		weekday: "long",
		timeZone: zone,
	}).format(new Date(value));
}

// "18,4": at most one decimal, Indonesian separators.
export function decimal(n: number): string {
	return new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 }).format(n);
}

// "123 KB" or "2,5 MB".
export function fileSize(bytes: number): string {
	return bytes < 1e6
		? `${Math.max(1, Math.round(bytes / 1e3))} KB`
		: `${decimal(bytes / 1e6)} MB`;
}

// "12 November 2026–25 Desember 2026": a period of calendar days (`YYYY-MM-DD`),
// each end as a long date.
export function period(from: string, to: string): string {
	return `${longDate(from, "UTC")}–${longDate(to, "UTC")}`;
}

// The date block of an Event card: the day and the short month ("20", "NOV"),
// in the Village's zone.
export function dayBlock(
	value: string,
	zone: string,
): { day: string; month: string } {
	const parts = new Intl.DateTimeFormat("id-ID", {
		day: "numeric",
		month: "short",
		timeZone: zone,
	}).formatToParts(new Date(value));
	const part = (type: string) =>
		parts.find((p) => p.type === type)?.value ?? "";
	return { day: part("day"), month: part("month").toUpperCase() };
}
