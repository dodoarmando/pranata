import type { LandmarkCategory } from "@/api/generated/model";

export const CATEGORY_LABELS: Record<LandmarkCategory, string> = {
	education: "Pendidikan",
	health: "Kesehatan",
	worship: "Tempat ibadah",
	government: "Pemerintahan",
	sport: "Olahraga",
	market: "Pasar dan usaha",
	tourism: "Wisata",
	other: "Lainnya",
};

// A category this build does not know, from a newer API, reads as "other".
export function landmarkLabel(category: string): string {
	return Object.hasOwn(CATEGORY_LABELS, category)
		? CATEGORY_LABELS[category as LandmarkCategory]
		: CATEGORY_LABELS.other;
}
