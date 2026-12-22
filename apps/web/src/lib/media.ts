import type { MediaVariant } from "@/api/generated/model";

// The smallest variant at least as wide as the width the screen shows the image
// at (the editor column's 720 px by default), else the widest one.
export function pickVariant(
	variants: MediaVariant[],
	target = 720,
): MediaVariant | undefined {
	const ascending = [...variants].sort((a, b) => a.width - b.width);
	return ascending.find((v) => v.width >= target) ?? ascending.at(-1);
}
