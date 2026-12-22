import type { DocumentType } from "@/api/public/model";

// The `jenis` slugs of the documents page: one per Document Type.
export const DOCUMENT_TYPE_SLUGS: Record<DocumentType, string> = {
	apbdes: "apbdes",
	apbdes_amendment: "apbdes-perubahan",
	realisation_report: "laporan-realisasi",
	rkpdes: "rkpdes",
	rpjmdes: "rpjmdes",
	village_regulation: "perdes",
	other: "lainnya",
};

// The kinds the search can narrow to (the API's `kind` values).
export type SearchKind =
	| "news_post"
	| "announcement"
	| "event"
	| "page"
	| "transparency_document";

// The `jenis` slugs of the search page: one per kind.
export const SEARCH_KIND_SLUGS: Record<SearchKind, string> = {
	news_post: "berita",
	announcement: "pengumuman",
	event: "agenda",
	page: "halaman",
	transparency_document: "dokumen",
};

// The key a slug stands for, or undefined for an unknown slug.
export function fromSlug<K extends string>(
	map: Record<K, string>,
	slug: string | undefined,
): K | undefined {
	if (slug === undefined) return undefined;
	return (Object.keys(map) as K[]).find((key) => map[key] === slug);
}

const QUERY_MAX = 100;
const QUERY_MIN = 2;

// The words to search: trimmed and cut to 100 characters, as the API takes
// them (the cut may end on a space, which the API would trim again); under 2 characters the page asks for more without calling the API.
export function searchQuery(q: string | undefined): {
	q: string;
	tooShort: boolean;
} {
	const text = (q ?? "").trim().slice(0, QUERY_MAX).trimEnd();
	return { q: text, tooShort: text.length < QUERY_MIN };
}
