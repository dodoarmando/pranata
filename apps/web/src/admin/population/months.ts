import type { MonthLine } from "@/api/generated/model";
import { formatTypedDate } from "@/lib/typed-date";

const MONTH = new Intl.DateTimeFormat("id-ID", {
	month: "long",
	year: "numeric",
	timeZone: "UTC",
});

/** "Desember 2026" from the first day of a month, "2026-12-01". */
export function monthName(firstDay: string): string {
	return MONTH.format(new Date(`${firstDay}T00:00:00Z`));
}

/** How far a month is (D-82). `waits` when somebody has to act on it. */
export function monthStatus(line: MonthLine): {
	label: string;
	waits: boolean;
} {
	switch (line.state) {
		case "open":
			return line.ended
				? { label: "Belum ditutup", waits: true }
				: { label: "Sedang berjalan", waits: false };
		case "closed":
			return { label: "Sudah ditutup, belum dikirim", waits: true };
		case "sent":
			return {
				label: line.sent_on
					? `Terkirim ${formatTypedDate(line.sent_on)}`
					: "Terkirim",
				waits: false,
			};
	}
}
