import { describe, expect, it } from "@rstest/core";
import {
	buildHead,
	notFoundHead,
	type Seo,
	textFromHtml,
	unpreparedHead,
} from "./seo";

const ORIGIN = "https://desa.example";
const VILLAGE = { name: "Contoh", overview_html: "<p>Desa &amp; warga</p>" };

type Tag = Record<string, unknown>;

function meta(head: { meta: Tag[] }, key: string): string | undefined {
	const tag = head.meta.find((m) => m.name === key || m.property === key);
	return tag?.content as string | undefined;
}

function title(head: { meta: Tag[] }): unknown {
	return head.meta.find((m) => "title" in m)?.title;
}

function canonical(head: { links: Tag[] }): unknown {
	return head.links.find((l) => l.rel === "canonical")?.href;
}

describe("buildHead", () => {
	it("home title names the village", () => {
		const head = buildHead({ title: "Beranda", path: "/" }, VILLAGE, ORIGIN);
		expect(title(head)).toBe("Desa Contoh — Situs Resmi Pemerintah Desa");
		expect(canonical(head)).toBe("https://desa.example/");
		expect(meta(head, "og:url")).toBe("https://desa.example/");
		expect(meta(head, "og:site_name")).toBe("Desa Contoh");
		expect(meta(head, "og:locale")).toBe("id_ID");
		expect(meta(head, "og:type")).toBe("website");
	});

	it("every page links the news feed", () => {
		const head = buildHead(
			{ title: "Profil", path: "/profil" },
			VILLAGE,
			ORIGIN,
		);
		expect(head.links).toContainEqual({
			rel: "alternate",
			type: "application/rss+xml",
			title: "Berita Desa Contoh",
			href: "/rss.xml",
		});
	});

	it("the tab shows the village's logo", () => {
		const variant = (width: number) => ({
			width,
			url: `/media/l-${width}.webp`,
		});
		const logo = { id: "l", variants: [32, 96, 480].map(variant) };
		const seo = { title: "Profil", path: "/profil" };
		const icons = (head: { links: Tag[] }) =>
			head.links.filter((link) => link.rel === "icon");
		expect(
			icons(buildHead(seo, { ...VILLAGE, settings: { logo } }, ORIGIN)),
		).toEqual([{ rel: "icon", href: "/media/l-96.webp" }]);
		// Without a logo, the product's: a browser with no icon asks for
		// /favicon.ico, which is not there.
		const fallback = [{ rel: "icon", href: "/assets/icon.svg" }];
		expect(icons(buildHead(seo, VILLAGE, ORIGIN))).toEqual(fallback);
		expect(icons(notFoundHead(VILLAGE))).toEqual(fallback);
	});

	it("page title gets the village suffix", () => {
		const head = buildHead(
			{ title: "Berita", path: "/berita" },
			VILLAGE,
			ORIGIN,
		);
		expect(title(head)).toBe("Berita · Desa Contoh");
		expect(meta(head, "og:title")).toBe("Berita · Desa Contoh");
	});

	it("canonical keeps only the page's own parameters", () => {
		const head = buildHead(
			{ title: "Berita", path: "/berita", query: { halaman: "2" } },
			VILLAGE,
			ORIGIN,
		);
		expect(canonical(head)).toBe("https://desa.example/berita?halaman=2");
		const sorted = buildHead(
			{
				title: "Berita",
				path: "/berita",
				query: { tahun: "2026", halaman: "2" },
			},
			VILLAGE,
			ORIGIN,
		);
		expect(canonical(sorted)).toBe(
			"https://desa.example/berita?halaman=2&tahun=2026",
		);
	});

	it("description is cut at a word boundary to 160", () => {
		const long = Array.from({ length: 60 }, (_, i) => `kata${i}`).join(" ");
		const head = buildHead(
			{ title: "Berita", path: "/berita", description: long },
			VILLAGE,
			ORIGIN,
		);
		const description = meta(head, "description") ?? "";
		expect(description.length).toBeLessThanOrEqual(160);
		const kept = description.replace(/…$/, "");
		expect(long.startsWith(kept)).toBe(true);
		expect(long[kept.length]).toBe(" ");
		expect(meta(head, "og:description")).toBe(description);

		const short = buildHead(
			{ title: "Berita", path: "/berita", description: "Pendek saja." },
			VILLAGE,
			ORIGIN,
		);
		expect(meta(short, "description")).toBe("Pendek saja.");
	});

	it("clip keeps a word ending at 159", () => {
		const described = (description: string) =>
			meta(
				buildHead(
					{ title: "Berita", path: "/berita", description },
					VILLAGE,
					ORIGIN,
				),
				"description",
			);
		const fits = `${"a".repeat(154)} bbbb`;
		expect(fits).toHaveLength(159);
		expect(described(`${fits} lagi`)).toBe(`${fits}…`);
		// One character more and the last word no longer fits.
		expect(described(`${fits}b lagi`)).toBe(`${"a".repeat(154)}…`);
	});

	it("og image picks the smallest variant of 1200 or wider and is absolute", () => {
		const seo: Seo = {
			title: "Berita",
			path: "/berita/a",
			type: "article",
			image: {
				id: "m1",
				alt: null,
				variants: [
					{ url: "/media/ab/abc-640.webp", width: 640 },
					{ url: "/media/ab/abc-1280.webp", width: 1280 },
					{ url: "/media/ab/abc-1920.webp", width: 1920 },
				],
			},
		};
		const head = buildHead(seo, VILLAGE, ORIGIN);
		expect(meta(head, "og:image")).toBe(
			"https://desa.example/media/ab/abc-1280.webp",
		);
		expect(meta(head, "og:image:width")).toBe("1280");
		expect(meta(head, "twitter:card")).toBe("summary_large_image");
		expect(meta(head, "og:type")).toBe("article");

		const plain = buildHead(
			{ title: "Berita", path: "/berita" },
			VILLAGE,
			ORIGIN,
		);
		expect(meta(plain, "og:image")).toBeUndefined();
		expect(meta(plain, "twitter:card")).toBe("summary");
	});

	it("og image has alt", () => {
		const altOf = (alt: string | null) =>
			meta(
				buildHead(
					{
						title: "Panen raya",
						path: "/berita/a",
						image: {
							id: "m1",
							alt,
							variants: [{ url: "/media/a-1280.webp", width: 1280 }],
						},
					},
					VILLAGE,
					ORIGIN,
				),
				"og:image:alt",
			);
		expect(altOf("Petani di sawah")).toBe("Petani di sawah");
		expect(altOf(null)).toBe("Panen raya");
		expect(altOf("  ")).toBe("Panen raya");

		const plain = buildHead(
			{ title: "Berita", path: "/berita" },
			VILLAGE,
			ORIGIN,
		);
		expect(meta(plain, "og:image:alt")).toBeUndefined();
	});

	it("json-ld escapes the closing script tag", () => {
		const head = buildHead(
			{
				title: "Berita",
				path: "/berita/a",
				jsonLd: [{ "@type": "NewsArticle", headline: "</script><b>x</b>" }],
			},
			VILLAGE,
			ORIGIN,
		);
		expect(head.scripts).toHaveLength(1);
		const script = head.scripts[0] as { type: string; children: string };
		expect(script.type).toBe("application/ld+json");
		expect(script.children).not.toContain("</script>");
		expect(script.children).not.toContain("<");
		expect(JSON.parse(script.children).headline).toBe("</script><b>x</b>");
	});

	it("description falls back to the overview text", () => {
		const head = buildHead({ title: "Beranda", path: "/" }, VILLAGE, ORIGIN);
		expect(meta(head, "description")).toBe("Desa & warga");
	});

	it("noindex adds the robots tag", () => {
		const head = buildHead(
			{ title: "Cari", path: "/cari", noindex: true },
			VILLAGE,
			ORIGIN,
		);
		expect(meta(head, "robots")).toBe("noindex");
		const indexed = buildHead(
			{ title: "Berita", path: "/berita" },
			VILLAGE,
			ORIGIN,
		);
		expect(meta(indexed, "robots")).toBeUndefined();
	});

	it("missing seo gives only the default title and the icon", () => {
		expect(buildHead(undefined, null, ORIGIN)).toEqual({
			meta: [{ title: "Pranata" }],
			links: [{ rel: "icon", href: "/assets/icon.svg" }],
			scripts: [],
		});
	});

	it("without a village the title stays bare", () => {
		const head = buildHead(
			{ title: "Situs desa belum disiapkan", path: "/", noindex: true },
			null,
			ORIGIN,
		);
		expect(title(head)).toBe("Situs desa belum disiapkan");
		expect(meta(head, "robots")).toBe("noindex");
		expect(canonical(head)).toBeUndefined();
		expect(meta(head, "og:url")).toBeUndefined();
	});
});

describe("notFoundHead", () => {
	it("not found head is noindex", () => {
		const head = notFoundHead(VILLAGE);
		expect(title(head)).toBe("Halaman tidak ditemukan · Desa Contoh");
		expect(meta(head, "robots")).toBe("noindex");
	});
});

describe("unpreparedHead", () => {
	it("unprepared site keeps its own title and is noindex", () => {
		const head = unpreparedHead();
		expect(title(head)).toBe("Situs desa belum disiapkan");
		expect(meta(head, "robots")).toBe("noindex");
		// Nothing but the tab's icon: no address of a site that does not exist.
		expect(head.links).toEqual([{ rel: "icon", href: "/assets/icon.svg" }]);
	});
});

describe("textFromHtml", () => {
	it("strips tags, decodes entities and collapses whitespace", () => {
		expect(
			textFromHtml("<p>A &lt;b&gt; &quot;c&quot;</p>\n<p>d&#39;e   f</p>"),
		).toBe(`A <b> "c" d'e f`);
	});

	it("textFromHtml joins inline tags", () => {
		expect(textFromHtml("<p>Ka<em>ta</em></p>")).toBe("Kata");
		expect(
			textFromHtml(
				'<p>Si<strong>ap</strong> <a href="https://desa.example">di</a>sini.</p>',
			),
		).toBe("Siap disini.");
	});

	it("keeps blocks apart", () => {
		expect(
			textFromHtml(
				"<h2>A</h2><h3>B</h3><ul><li><p>C</p></li><li><p>D<br>E</p></li></ul><blockquote><p>F</p></blockquote><table><tbody><tr><th><p>G</p></th><td><p>H</p></td></tr></tbody></table><div>I</div>J",
			),
		).toBe("A B C D E F G H I J");
		expect(textFromHtml("K<br/>L<li>M</li>N<td>O</td>P")).toBe("K L M N O P");
	});

	it("is null when empty", () => {
		expect(textFromHtml("<p> </p>")).toBeNull();
		expect(textFromHtml(null)).toBeNull();
		expect(textFromHtml(undefined)).toBeNull();
	});
});
