import {
	CACHED_SEARCH_KEYS,
	type CachedSearchKey,
} from "@/lib/site/search-keys";

// The shape each parameter a public page reads (lib/site/search-keys.ts)
// must have. Any other parameter (tracking tags such as `utm_*` or `fbclid`,
// or `q` outside /cari) is dropped from the key, so shared links hit the
// canonical page; no loader reads it, so the page is the canonical one too.
const PARAMS: Record<CachedSearchKey, RegExp> = {
	halaman: /^[1-9]\d{0,3}$/,
	kategori: /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i,
	waktu: /^lalu$/,
	jenis: /^[a-z-]{2,30}$/,
	tahun: /^\d{4}$/,
};

const SEARCH_PATH = /^\/cari(?:\/|$)/;

// The HTML cache key for a request, or null to bypass the cache: search
// results, and any allowlisted parameter that is repeated or malformed (so
// nobody can fill the cache with junk values).
export function cacheKey(url: URL): string | null {
	if (SEARCH_PATH.test(url.pathname)) {
		return null;
	}
	const parts: string[] = [];
	for (const name of [...CACHED_SEARCH_KEYS].sort()) {
		const values = url.searchParams.getAll(name);
		if (values.length === 0) {
			continue;
		}
		const value = values[0] as string;
		if (values.length > 1 || !PARAMS[name].test(value)) {
			return null;
		}
		parts.push(`${name}=${value}`);
	}
	return parts.length === 0
		? url.pathname
		: `${url.pathname}?${parts.join("&")}`;
}
