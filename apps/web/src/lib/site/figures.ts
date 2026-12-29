import type { PublicPopulation, ShownCount } from "@/api/public/model";
import { formatCount } from "@/lib/format-count";
import { longDate } from "@/lib/site/format";

// The population figures as a visitor reads them (D-89). The API decides what
// is folded or hidden; this only words it.

export const AGE_BANDS = [
	"0–4 tahun",
	"5–14 tahun",
	"15–24 tahun",
	"25–59 tahun",
	"60 tahun ke atas",
];

export function shownCount(count: ShownCount): string {
	switch (count.kind) {
		case "exact":
			return formatCount(count.count);
		case "under_five":
			return "kurang dari 5";
		case "five_or_more":
			return "5 atau lebih";
		case "withheld":
			return "tidak ditampilkan";
	}
}

// Each figure's bar, in percent of the largest exact one. A figure in words has
// no bar: its length would tell what the words do not.
export function barWidths(counts: ShownCount[]): (number | null)[] {
	const largest = Math.max(
		0,
		...counts.map((c) => (c.kind === "exact" ? c.count : 0)),
	);
	return counts.map((c) => {
		if (c.kind !== "exact") return null;
		return largest ? (c.count / largest) * 100 : 0;
	});
}

// "Keadaan 31 Januari 2027": the day the figures hold for, a calendar day.
export function asOfNote({
	as_of,
	demo,
}: Pick<PublicPopulation, "as_of" | "demo">): string {
	const note = `Keadaan ${longDate(as_of, "UTC")}`;
	return demo ? `${note} · Data contoh` : note;
}
