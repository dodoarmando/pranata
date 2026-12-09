import { describe, expect, it } from "@rstest/core";
import {
	searchPageDeps,
	searchPageSearch,
	siteSearch,
	siteSearchDeps,
} from "@/lib/site/route-options";
import { cacheKey } from "./cache-key";

const key = (path: string) => cacheKey(new URL(`http://localhost${path}`));
const UUID = "0194f3a2-7b1c-7e55-8d3a-5f0c2a9b1e44";

describe("cacheKey", () => {
	it("is the pathname without parameters", () => {
		expect(key("/berita")).toBe("/berita");
		expect(key("/")).toBe("/");
	});

	it("drops parameters that are not allowlisted", () => {
		expect(key("/berita?utm_source=wa&fbclid=abc")).toBe("/berita");
		expect(key("/berita?halaman=2&utm_source=wa")).toBe("/berita?halaman=2");
	});

	it("sorts the allowlisted parameters by name", () => {
		expect(key("/dokumen?tahun=2025&jenis=perdes&halaman=3")).toBe(
			"/dokumen?halaman=3&jenis=perdes&tahun=2025",
		);
		expect(key("/dokumen?tahun=2025&halaman=3")).toBe(
			key("/dokumen?halaman=3&tahun=2025"),
		);
	});

	it("bypasses /cari", () => {
		expect(key("/cari")).toBeNull();
		expect(key("/cari?q=desa")).toBeNull();
		expect(key("/cari/")).toBeNull();
		expect(key("/carina")).toBe("/carina");
	});

	it("checks halaman", () => {
		expect(key("/berita?halaman=1")).toBe("/berita?halaman=1");
		expect(key("/berita?halaman=9999")).toBe("/berita?halaman=9999");
		for (const bad of ["0", "01", "10000", "-1", "abc", "", "1.5"]) {
			expect(key(`/berita?halaman=${bad}`)).toBeNull();
		}
	});

	it("checks kategori", () => {
		expect(key(`/berita?kategori=${UUID}`)).toBe(`/berita?kategori=${UUID}`);
		expect(key("/berita?kategori=semua")).toBeNull();
		expect(key(`/berita?kategori=${UUID}x`)).toBeNull();
	});

	it("checks waktu", () => {
		expect(key("/agenda?waktu=lalu")).toBe("/agenda?waktu=lalu");
		expect(key("/agenda?waktu=depan")).toBeNull();
	});

	it("checks jenis", () => {
		expect(key("/dokumen?jenis=peraturan-desa")).toBe(
			"/dokumen?jenis=peraturan-desa",
		);
		for (const bad of ["a", "Perdes", "perdes1", `${"a".repeat(31)}`]) {
			expect(key(`/dokumen?jenis=${bad}`)).toBeNull();
		}
	});

	it("checks tahun", () => {
		expect(key("/dokumen?tahun=2026")).toBe("/dokumen?tahun=2026");
		expect(key("/dokumen?tahun=26")).toBeNull();
		expect(key("/dokumen?tahun=20266")).toBeNull();
	});

	it("bypasses a repeated allowlisted parameter", () => {
		expect(key("/berita?halaman=1&halaman=2")).toBeNull();
	});

	// What a cached route's loader reads (its loaderDeps, also part of the
	// dehydrated match id) must be exactly what the key keeps; otherwise one
	// visitor's address renders the entry every other visitor gets.
	it("keeps every parameter a cached route's loader reads", () => {
		const values: Record<string, string> = {
			halaman: "2",
			kategori: UUID,
			waktu: "lalu",
			jenis: "perdes",
			tahun: "2026",
			q: "desa",
			utm_source: "wa",
			fbclid: "abc",
		};
		const all = new URLSearchParams(values).toString();
		const queries = [
			...Object.entries(values).map(([name, value]) => `${name}=${value}`),
			all,
		];
		for (const query of queries) {
			const url = new URL(`http://localhost/berita?${query}`);
			// As router-core builds it: the raw search, then the validated one.
			const raw = Object.fromEntries(url.searchParams);
			const deps = siteSearchDeps({ search: { ...raw, ...siteSearch(raw) } });
			const kept = (cacheKey(url) ?? "").split("?")[1] ?? "";
			expect(Object.fromEntries(new URLSearchParams(kept)), query).toEqual(
				deps,
			);
		}
	});

	it("leaves the words to the search page, which it bypasses", () => {
		const url = new URL("http://localhost/cari?q=desa&jenis=berita&x=1");
		const raw = Object.fromEntries(url.searchParams);
		const search = { ...raw, ...searchPageSearch(raw) };
		expect(searchPageDeps({ search })).toEqual({ q: "desa", jenis: "berita" });
		expect(cacheKey(url)).toBeNull();
	});
});
