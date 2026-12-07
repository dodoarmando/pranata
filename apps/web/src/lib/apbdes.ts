import type { Amounts, Totals } from "@/api/generated/model";

// The fourteen lines of an APBDes, in the order of the API (D-27). A key is
// `group.field`, the same string the API uses in field errors and warnings.
export const INCOME_KEYS: LineKey[] = [
	"income.pad",
	"income.dana_desa",
	"income.tax_share",
	"income.add",
	"income.province_aid",
	"income.regency_aid",
	"income.other",
];

export const SPENDING_KEYS: LineKey[] = [
	"spending.governance",
	"spending.development",
	"spending.community",
	"spending.empowerment",
	"spending.emergency",
];

export const FINANCING_KEYS: LineKey[] = [
	"financing.receipts",
	"financing.expenditures",
];

export const LINE_KEYS = [
	"income.pad",
	"income.dana_desa",
	"income.tax_share",
	"income.add",
	"income.province_aid",
	"income.regency_aid",
	"income.other",
	"spending.governance",
	"spending.development",
	"spending.community",
	"spending.empowerment",
	"spending.emergency",
	"financing.receipts",
	"financing.expenditures",
] as const;

export type LineKey = (typeof LINE_KEYS)[number];

export const LINE_LABELS: Record<LineKey, string> = {
	"income.pad": "Pendapatan Asli Desa (PAD)",
	"income.dana_desa": "Dana Desa",
	"income.tax_share": "Bagi hasil pajak dan retribusi",
	"income.add": "Alokasi Dana Desa (ADD)",
	"income.province_aid": "Bantuan keuangan provinsi",
	"income.regency_aid": "Bantuan keuangan kabupaten/kota",
	"income.other": "Pendapatan lain-lain",
	"spending.governance": "Penyelenggaraan Pemerintahan Desa",
	"spending.development": "Pelaksanaan Pembangunan Desa",
	"spending.community": "Pembinaan Kemasyarakatan",
	"spending.empowerment": "Pemberdayaan Masyarakat",
	"spending.emergency": "Penanggulangan Bencana, Keadaan Darurat dan Mendesak",
	"financing.receipts": "Penerimaan pembiayaan",
	"financing.expenditures": "Pengeluaran pembiayaan",
};

export type LineValues = Record<LineKey, number>;

export function isLineKey(key: string): key is LineKey {
	return (LINE_KEYS as readonly string[]).includes(key);
}

// Amounts as the API sends them, flattened by line key.
export function toValues(a: Amounts): LineValues {
	return {
		"income.pad": a.income.pad,
		"income.dana_desa": a.income.dana_desa,
		"income.tax_share": a.income.tax_share,
		"income.add": a.income.add,
		"income.province_aid": a.income.province_aid,
		"income.regency_aid": a.income.regency_aid,
		"income.other": a.income.other,
		"spending.governance": a.spending.governance,
		"spending.development": a.spending.development,
		"spending.community": a.spending.community,
		"spending.empowerment": a.spending.empowerment,
		"spending.emergency": a.spending.emergency,
		"financing.receipts": a.financing.receipts,
		"financing.expenditures": a.financing.expenditures,
	};
}

export function toAmounts(v: LineValues): Amounts {
	return {
		income: {
			pad: v["income.pad"],
			dana_desa: v["income.dana_desa"],
			tax_share: v["income.tax_share"],
			add: v["income.add"],
			province_aid: v["income.province_aid"],
			regency_aid: v["income.regency_aid"],
			other: v["income.other"],
		},
		spending: {
			governance: v["spending.governance"],
			development: v["spending.development"],
			community: v["spending.community"],
			empowerment: v["spending.empowerment"],
			emergency: v["spending.emergency"],
		},
		financing: {
			receipts: v["financing.receipts"],
			expenditures: v["financing.expenditures"],
		},
	};
}

// Mirrors `apps/api/src/apbdes/compute.rs`, so the screen follows what is typed.
export function totals(a: Amounts): Totals {
	const sum = (parts: number[]) =>
		parts.reduce((total, part) => total + part, 0);
	const v = toValues(a);
	const income = sum(INCOME_KEYS.map((key) => v[key]));
	const spending = sum(SPENDING_KEYS.map((key) => v[key]));
	const surplus = income - spending;
	const net = v["financing.receipts"] - v["financing.expenditures"];
	return {
		income,
		spending,
		surplus,
		net_financing: net,
		remaining: surplus + net,
	};
}

// `part` as basis points (hundredths of a percent) of `whole`, rounded half
// up; null without a whole. BigInt, because 10^15 times 20 000 passes 2^53.
export function basisPoints(part: number, whole: number): number | null {
	if (whole === 0) return null;
	const p = BigInt(part);
	const w = BigInt(whole);
	const numerator = p * 20_000n + w;
	const denominator = w * 2n;
	let quotient = numerator / denominator;
	// Floor, like `div_euclid` for a positive divisor.
	if (numerator % denominator < 0n) quotient -= 1n;
	return Number(quotient);
}

// 3332 -> "33,32%".
export function formatPercent(bp: number | null): string {
	if (bp === null) return "—";
	const whole = Math.trunc(bp / 100);
	const cents = String(Math.abs(bp % 100)).padStart(2, "0");
	return `${whole},${cents}%`;
}

// "APBDes", "APBDes Perubahan", "APBDes Perubahan ke-2".
export function versionLabel(number: number): string {
	return number <= 1 ? "APBDes" : `APBDes ${versionTabLabel(number)}`;
}

// The tab name: "APBDes", "Perubahan", "Perubahan ke-2".
export function versionTabLabel(number: number): string {
	if (number <= 1) return "APBDes";
	return number === 2 ? "Perubahan" : `Perubahan ke-${number - 1}`;
}

// Every line at 0: a version or realisation not filled in yet.
export function zeroValues(): LineValues {
	return Object.fromEntries(LINE_KEYS.map((key) => [key, 0])) as LineValues;
}
