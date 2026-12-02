import type { MediaVariant } from "@/api/generated/model";

// Picks the variant closest to the width the screen shows the image at (the
// editor column's 720 px by default).
export function pickVariant(
	variants: MediaVariant[],
	target = 720,
): MediaVariant | undefined {
	return [...variants].sort(
		(a, b) => Math.abs(a.width - target) - Math.abs(b.width - target),
	)[0];
}
