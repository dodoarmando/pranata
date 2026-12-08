export type HtmlCacheOptions = {
	max?: number;
	ttlMs?: number;
	// How long an expired copy stays available to `getStale`.
	staleMs?: number;
	now?: () => number;
};

// A rendered page plus the response headers worth replaying on a HIT.
export type CachedPage = { html: string; headers: [string, string][] };

export type HtmlCache = {
	// A fresh copy only.
	get(key: string): CachedPage | undefined;
	// A copy no older than `staleMs`, fresh or expired.
	getStale(key: string): CachedPage | undefined;
	set(key: string, page: CachedPage): void;
	// Drops fresh and stale copies alike.
	purgeAll(): void;
	// Entries held, fresh or stale.
	size(): number;
};

type Entry = { page: CachedPage; storedAt: number };

// In-memory LRU of rendered public pages. A Map keeps insertion order, so the
// first key is always the least recently used one.
export function createHtmlCache(opts: HtmlCacheOptions): HtmlCache {
	const max = opts.max ?? 500;
	const ttlMs = opts.ttlMs ?? 300_000;
	const staleMs = Math.max(opts.staleMs ?? 86_400_000, ttlMs);
	const now = opts.now ?? Date.now;
	const entries = new Map<string, Entry>();

	// The entry within `window` of its storing, marked most recently used.
	const read = (key: string, window: number): CachedPage | undefined => {
		const entry = entries.get(key);
		if (!entry) {
			return undefined;
		}
		if (now() - entry.storedAt >= staleMs) {
			entries.delete(key);
			return undefined;
		}
		if (now() - entry.storedAt >= window) {
			return undefined;
		}
		entries.delete(key);
		entries.set(key, entry);
		return entry.page;
	};

	return {
		get: (key) => read(key, ttlMs),
		getStale: (key) => read(key, staleMs),
		set(key, page) {
			entries.delete(key);
			entries.set(key, { page, storedAt: now() });
			while (entries.size > max) {
				const oldest = entries.keys().next();
				if (oldest.done) {
					break;
				}
				entries.delete(oldest.value);
			}
		},
		purgeAll() {
			entries.clear();
		},
		size() {
			return entries.size;
		},
	};
}
