import type {
	Balance,
	Counts,
	Four,
	MonthDetail,
	MonthLine,
} from "@/api/generated/model";

// A month as the API sends it, with invented figures, for the tests.

export const four = (wni_l = 0, wni_p = 0, wna_l = 0, wna_p = 0): Four => ({
	wni_l,
	wni_p,
	wna_l,
	wna_p,
});

const balance = (families: number, people: Four): Balance => ({
	families,
	people,
});

export const counts = (change: Partial<Counts> = {}): Counts => ({
	opening: balance(40, four(61, 62)),
	born: four(1, 2),
	arrived: four(4, 3),
	died: four(5),
	left: four(0, 6),
	closing: balance(41, four(63, 64)),
	...change,
});

export const monthLine = (change: Partial<MonthLine> = {}): MonthLine => ({
	month: "2026-12-01",
	state: "open",
	ended: false,
	can: [],
	...change,
});

export const monthDetail = (
	change: Partial<MonthDetail> = {},
): MonthDetail => ({
	line: monthLine(),
	rows: [{ id: "h1", name: "Mawar", counts: counts(), notes: [] }],
	total: counts(),
	difference: null,
	closed_at: null,
	sent_note: null,
	...change,
});
