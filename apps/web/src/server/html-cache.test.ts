import { describe, expect, it } from "@rstest/core";
import { type CachedPage, createHtmlCache } from "./html-cache";

const page = (html: string): CachedPage => ({ html, headers: [] });

describe("html cache", () => {
	it("evicts least recently used", () => {
		const cache = createHtmlCache({ max: 2, ttlMs: 1000 });
		cache.set("/a", page("A"));
		cache.set("/b", page("B"));
		// Reading /a makes /b the least recently used entry.
		expect(cache.get("/a")?.html).toBe("A");
		cache.set("/c", page("C"));
		expect(cache.get("/b")).toBeUndefined();
		expect(cache.get("/a")?.html).toBe("A");
		expect(cache.get("/c")?.html).toBe("C");
		expect(cache.size()).toBe(2);
	});

	it("counts stale entries against the bound", () => {
		let now = 0;
		const cache = createHtmlCache({
			max: 2,
			ttlMs: 10,
			staleMs: 1000,
			now: () => now,
		});
		cache.set("/a", page("A"));
		cache.set("/b", page("B"));
		now += 50;
		cache.set("/c", page("C"));
		expect(cache.size()).toBe(2);
		expect(cache.getStale("/a")).toBeUndefined();
	});

	it("expires after ttl", () => {
		let now = 1_000;
		const cache = createHtmlCache({ max: 10, ttlMs: 500, now: () => now });
		cache.set("/a", page("A"));
		now += 499;
		expect(cache.get("/a")?.html).toBe("A");
		now += 2;
		expect(cache.get("/a")).toBeUndefined();
	});

	it("stale copy is served within the stale window and not after", () => {
		let now = 1_000;
		const cache = createHtmlCache({
			max: 10,
			ttlMs: 500,
			staleMs: 5_000,
			now: () => now,
		});
		cache.set("/a", page("A"));
		now += 600;
		expect(cache.get("/a")).toBeUndefined();
		expect(cache.getStale("/a")?.html).toBe("A");
		now += 4_399;
		expect(cache.getStale("/a")?.html).toBe("A");
		now += 2;
		expect(cache.getStale("/a")).toBeUndefined();
		expect(cache.size()).toBe(0);
	});

	it("keeps the headers it was given", () => {
		const cache = createHtmlCache({});
		cache.set("/a", { html: "A", headers: [["link", "<x>; rel=preload"]] });
		expect(cache.get("/a")?.headers).toEqual([["link", "<x>; rel=preload"]]);
	});

	it("purgeAll empties", () => {
		const cache = createHtmlCache({ max: 10, ttlMs: 1000 });
		cache.set("/a", page("A"));
		cache.set("/b", page("B"));
		cache.purgeAll();
		expect(cache.size()).toBe(0);
		expect(cache.get("/a")).toBeUndefined();
	});

	it("purge drops stale copies", () => {
		let now = 0;
		const cache = createHtmlCache({
			max: 10,
			ttlMs: 10,
			staleMs: 1000,
			now: () => now,
		});
		cache.set("/a", page("A"));
		now += 100;
		expect(cache.getStale("/a")?.html).toBe("A");
		cache.purgeAll();
		expect(cache.getStale("/a")).toBeUndefined();
	});

	it("uses the documented defaults", () => {
		let now = 0;
		const cache = createHtmlCache({ now: () => now });
		cache.set("/a", page("A"));
		expect(cache.get("/a")?.html).toBe("A");
		now += 300_001;
		expect(cache.get("/a")).toBeUndefined();
		now += 86_000_000;
		expect(cache.getStale("/a")?.html).toBe("A");
		now += 400_000;
		expect(cache.getStale("/a")).toBeUndefined();
	});
});
