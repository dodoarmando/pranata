// The query parameters a cached public page may read: its loaderDeps keep
// these and nothing else (siteSearch), and the HTML cache key keeps exactly
// these (server/cache-key.ts checks each one's shape). A parameter a loader
// read but the key dropped would let one visitor's address render the entry
// every other visitor gets: the dehydrated match id would then differ from
// the visitor's own, and hydration would load the page again. `q` is not
// here: only /cari reads it, and the cache bypasses /cari.
export const CACHED_SEARCH_KEYS = [
	"halaman",
	"kategori",
	"waktu",
	"jenis",
	"tahun",
] as const;

export type CachedSearchKey = (typeof CACHED_SEARCH_KEYS)[number];
