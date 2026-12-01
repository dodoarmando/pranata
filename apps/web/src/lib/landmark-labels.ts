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
