import type { TenureKind } from "@/api/generated/model";
import { MONTHS } from "./audit-time";

export const TENURE_KIND_LABELS: Record<TenureKind, string> = {
	definitive: "Definitif",
	appointee: "Pj.",
	acting: "Plt.",
};

/** "2021-06-01" as "1 Jun 2021"; the time of a timestamp is ignored. */
export function formatDate(iso: string): string {
	const [year, month, day] = iso.slice(0, 10).split("-");
	return `${Number(day)} ${MONTHS[Number(month) - 1]} ${year}`;
}

/** Today's date as `YYYY-MM-DD` in an IANA time zone. */
export function todayIn(timeZone: string, now: Date = new Date()): string {
	return new Intl.DateTimeFormat("en-CA", {
		timeZone,
		year: "numeric",
		month: "2-digit",
		day: "2-digit",
	}).format(now);
}
