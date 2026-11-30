// Mirrors apps/api/src/village/colour.rs (WCAG 2.x), so the settings screen
// warns about a light colour before the API would refuse it (D-09).

/** Contrast the API demands between a Village colour and white text. */
export const MIN_CONTRAST = 4.5;

function linear(channel: number): number {
	const c = channel / 255;
	return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** Whether `value` is `#` followed by six hexadecimal digits, any case. */
export function isHexColour(value: string): boolean {
	return /^#[0-9a-f]{6}$/i.test(value);
}

/** The contrast ratio between white and `hex`; a malformed value counts as white. */
export function contrastWithWhite(hex: string): number {
	const channel = (at: number) => {
		const parsed = isHexColour(hex)
			? Number.parseInt(hex.slice(at, at + 2), 16)
			: 255;
		return parsed;
	};
	const luminance =
		0.2126 * linear(channel(1)) +
		0.7152 * linear(channel(3)) +
		0.0722 * linear(channel(5));
	return 1.05 / (luminance + 0.05);
}
