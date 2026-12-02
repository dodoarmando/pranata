import type { DocumentType } from "@/api/generated/model";

export const DOCUMENT_TYPE_LABELS: Record<DocumentType, string> = {
	apbdes: "APBDes",
	apbdes_amendment: "APBDes Perubahan",
	realisation_report: "Laporan realisasi",
	rkpdes: "RKPDes",
	rpjmdes: "RPJMDes",
	village_regulation: "Peraturan desa",
	other: "Lainnya",
};

// The filter groups of the public documents page: each is a set of types.
export const DOCUMENT_GROUPS: { label: string; types: DocumentType[] }[] = [
	{ label: "APBDes", types: ["apbdes", "apbdes_amendment"] },
	{ label: "Laporan realisasi", types: ["realisation_report"] },
	{ label: "Perencanaan", types: ["rkpdes", "rpjmdes"] },
	{ label: "Peraturan desa", types: ["village_regulation"] },
];

// The group a type belongs to, or null for a type no group lists ("Lainnya").
export function groupOf(type: DocumentType): string | null {
	return (
		DOCUMENT_GROUPS.find((group) => group.types.includes(type))?.label ?? null
	);
}

const KB = 1024;
const MB = KB * KB;

// "1,2 MB" or "980 KB": the size of a file, in the Indonesian decimal comma.
export function formatBytes(n: number): string {
	if (n >= MB) return `${(n / MB).toFixed(1).replace(".", ",")} MB`;
	if (n >= KB) return `${Math.round(n / KB)} KB`;
	return `${n} B`;
}
