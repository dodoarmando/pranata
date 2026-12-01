import type { Dimension, EditionStatus, Scale } from "@/api/generated/model";

/** Score units per whole point: IDM keeps four decimals, Indeks Desa two. */
const DECIMALS: Record<Scale, number> = { idm: 4, indeks_desa: 2 };
const MAX_UNITS = 10_000;

export const STATUS_LABELS: Record<EditionStatus, string> = {
	very_underdeveloped: "Sangat Tertinggal",
	underdeveloped: "Tertinggal",
	developing: "Berkembang",
	advanced: "Maju",
	independent: "Mandiri",
};

export const DIMENSION_LABELS: Record<Dimension, string> = {
	social_resilience: "Ketahanan Sosial",
	economic_resilience: "Ketahanan Ekonomi",
	environmental_resilience: "Ketahanan Lingkungan",
	basic_services: "Layanan Dasar",
	social: "Sosial",
	economy: "Ekonomi",
	environment: "Lingkungan",
	accessibility: "Aksesibilitas",
	governance: "Tata Kelola Pemerintahan",
};

/** The dimensions of a scale, in the order the ministry lists them. */
export const SCALE_DIMENSIONS: Record<Scale, Dimension[]> = {
	idm: ["social_resilience", "economic_resilience", "environmental_resilience"],
	indeks_desa: [
		"basic_services",
		"social",
		"economy",
		"environment",
		"accessibility",
		"governance",
	],
};

/** Before 2024 the ministry published the IDM; from 2024 the Indeks Desa. */
export function scaleForYear(year: number): Scale {
	return year < 2024 ? "idm" : "indeks_desa";
}

/** "0,7142" for IDM, "72,48" for Indeks Desa. */
export function formatScore(units: number, scale: Scale): string {
	const decimals = DECIMALS[scale];
	const factor = 10 ** decimals;
	const whole = Math.floor(units / factor);
	const fraction = String(units % factor).padStart(decimals, "0");
	return `${whole},${fraction}`;
}

/**
 * Score units from what an Administrator typed: a comma or a dot as the
 * decimal sign, at most the scale's decimals, inside the scale's range.
 */
export function parseScore(text: string, scale: Scale): number | null {
	const match = /^(\d+)(?:[.,](\d+))?$/.exec(text.trim());
	if (!match) return null;
	const decimals = DECIMALS[scale];
	const fraction = match[2] ?? "";
	if (fraction.length > decimals) return null;
	const units =
		Number(match[1]) * 10 ** decimals + Number(fraction.padEnd(decimals, "0"));
	return units <= MAX_UNITS ? units : null;
}
