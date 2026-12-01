const DECIMAL = /^(-?\d+)(?:[.,](\d+))?$/;

/**
 * A number typed with a decimal comma or dot, or `null` when the text is not
 * a number or has more than `decimals` decimals.
 */
export function parseDecimal(text: string, decimals: number): number | null {
	const match = DECIMAL.exec(text.trim());
	if (!match) return null;
	if ((match[2]?.length ?? 0) > decimals) return null;
	return Number(`${match[1]}.${match[2] ?? "0"}`);
}

function scaled(text: string, decimals: number, factor: number): number | null {
	const value = parseDecimal(text, decimals);
	return value === null ? null : Math.round(value * factor);
}

function shown(value: number, decimals: number): string {
	return value.toFixed(decimals).replace(".", ",");
}

/** Square metres from the area typed in km² (two decimals). */
export function km2ToSquareMetres(text: string): number | null {
	return scaled(text, 2, 1_000_000);
}

/** Metres from the distance typed in km (one decimal). */
export function kmToMetres(text: string): number | null {
	return scaled(text, 1, 1_000);
}

/** "7,86" for 7 860 000 m². */
export function squareMetresToKm2(squareMetres: number): string {
	return shown(squareMetres / 1_000_000, 2);
}

/** "4,5" for 4 500 m. */
export function metresToKm(metres: number): string {
	return shown(metres / 1_000, 1);
}

/** A latitude or longitude typed with a comma or dot, up to 6 decimals. */
export function parseCoordinate(text: string): number | null {
	return parseDecimal(text, 6);
}

/** "-6,208763": a coordinate as the inputs show it. */
export function formatCoordinate(value: number): string {
	return String(value).replace(".", ",");
}
