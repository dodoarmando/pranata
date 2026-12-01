import type { MediaVariant } from "@/api/generated/model";

// Picks the variant closest to what the editor column shows.
export function pickVariant(
	variants: MediaVariant[],
): MediaVariant | undefined {
	return [...variants].sort(
		(a, b) => Math.abs(a.width - 720) - Math.abs(b.width - 720),
	)[0];
}
