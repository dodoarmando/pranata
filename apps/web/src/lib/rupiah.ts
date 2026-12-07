// Whole rupiah, as people write them in Indonesia (D-27): dots group the
// thousands, a comma would start the cents.
const MAX_AMOUNT = 1_000_000_000_000_000;
// Digits alone, or groups of three after one to three leading digits.
const WHOLE = /^(\d+|\d{1,3}(\.\d{3})+)$/;

// `null` when the text is not a whole rupiah amount from zero to 10^15.
// Accepts an `Rp` prefix, spaces, thousands dots and a `,0` or `,00` tail;
// empty text is 0.
export function parseRupiah(text: string): number | null {
	let rest = text.trim().replace(/^rp\.?/i, "");
	rest = rest.replace(/\s+/g, "");
	rest = rest.replace(/,0{1,2}$/, "");
	if (rest === "") return 0;
	if (!WHOLE.test(rest)) return null;
	const value = Number(rest.replaceAll(".", ""));
	return value <= MAX_AMOUNT ? value : null;
}

// "2.420.000.000", for the inputs.
export function formatPlain(n: number): string {
	const sign = n < 0 ? "-" : "";
	return sign + String(Math.abs(n)).replace(/\B(?=(\d{3})+$)/g, ".");
}

// "Rp 2.420.000.000"; a deficit reads "-Rp 57.000.000".
export function formatRupiah(n: number): string {
	return `${n < 0 ? "-" : ""}Rp ${formatPlain(Math.abs(n))}`;
}
