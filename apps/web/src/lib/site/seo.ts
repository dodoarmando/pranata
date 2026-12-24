import type { MediaRef } from "@/api/public/model";
import { pickVariant } from "@/lib/media";

// What a public route's loader says about its page; `seoHead` turns it into
// head tags. `path` is the canonical path and `query` holds only the page's
// own parameters (for example `{ halaman: "2" }`), never tracking ones.
export type Seo = {
	title: string;
	description?: string | null;
	path: string;
	query?: Record<string, string>;
	image?: MediaRef | null;
	type?: "website" | "article";
	jsonLd?: object[];
	noindex?: boolean;
};

export type SeoVillage = {
	name: string;
	overview_html?: string | null;
	settings?: { logo?: MediaRef | null };
};

type Meta =
	| { title: string }
	| { name: string; content: string }
	| { property: string; content: string };
type Link = { rel: string; href: string; type?: string; title?: string };
type Script = { type: string; children: string };
export type Head = { meta: Meta[]; links: Link[]; scripts: Script[] };

const DEFAULT_TITLE = "Pranata";
const DESCRIPTION_MAX = 160;
const OG_IMAGE_WIDTH = 1200;
const ICON_WIDTH = 64;

const ENTITIES: Record<string, string> = {
	"&amp;": "&",
	"&lt;": "<",
	"&gt;": ">",
	"&quot;": '"',
	"&#39;": "'",
};

// The tags that end a word. Every other tag is inline and may sit inside one.
const BLOCK_TAG = /<\/?(?:p|h[1-6]|li|br|td|th|blockquote|div)\b[^>]*>/g;

// Plain text from sanitized HTML, for descriptions; null when nothing is left.
export function textFromHtml(html: string | null | undefined): string | null {
	if (!html) return null;
	const text = html
		.replace(BLOCK_TAG, " ")
		.replace(/<[^>]*>/g, "")
		.replace(
			/&(?:amp|lt|gt|quot|#39);/g,
			(entity) => ENTITIES[entity] ?? entity,
		)
		.replace(/\s+/g, " ")
		.trim();
	return text === "" ? null : text;
}

// At most 160 characters, cut after a whole word.
function clip(text: string): string {
	if (text.length <= DESCRIPTION_MAX) return text;
	// The words get 159 characters, the ellipsis the last. The search includes
	// the 160th, so a word ending right at 159 is kept.
	const end = text.lastIndexOf(" ", DESCRIPTION_MAX - 1);
	const cut = end > 0 ? end : DESCRIPTION_MAX - 1;
	return `${text.slice(0, cut).trimEnd()}…`;
}

function canonicalUrl(origin: string, seo: Seo): string {
	const params = new URLSearchParams(
		Object.entries(seo.query ?? {}).sort(([a], [b]) =>
			a < b ? -1 : a > b ? 1 : 0,
		),
	).toString();
	return `${origin}${seo.path}${params ? `?${params}` : ""}`;
}

// JSON inside <script> must never contain "</script>"; escaping every "<"
// keeps it valid JSON and inert HTML.
function jsonLdScript(entry: object): Script {
	return {
		type: "application/ld+json",
		children: JSON.stringify(entry).replace(/</g, "\\u003c"),
	};
}

// The browser tab's icon: the Village's logo, or the product's without one.
function icon(village: SeoVillage | null): Link {
	const logo = pickVariant(village?.settings?.logo?.variants ?? [], ICON_WIDTH);
	return { rel: "icon", href: logo?.url ?? "/assets/icon.svg" };
}

export function buildHead(
	seo: Seo | undefined,
	village: SeoVillage | null,
	origin: string,
): Head {
	// The loader failed: the error page.
	if (!seo) {
		return {
			meta: [{ title: DEFAULT_TITLE }],
			links: [icon(village)],
			scripts: [],
		};
	}
	// No Village yet (the unprepared site): the page's own title, nothing
	// that names or links a site that does not exist.
	if (!village) {
		const meta: Meta[] = [{ title: seo.title }];
		if (seo.noindex) meta.push({ name: "robots", content: "noindex" });
		return { meta, links: [icon(null)], scripts: [] };
	}
	const siteName = `Desa ${village.name}`;
	const title =
		seo.path === "/"
			? `${siteName} — Situs Resmi Pemerintah Desa`
			: `${seo.title} · ${siteName}`;
	const description = seo.description || textFromHtml(village.overview_html);
	const url = canonicalUrl(origin, seo);
	const image = seo.image && pickVariant(seo.image.variants, OG_IMAGE_WIDTH);

	const meta: Meta[] = [{ title }];
	if (description)
		meta.push({ name: "description", content: clip(description) });
	meta.push(
		{ property: "og:title", content: title },
		...(description
			? [{ property: "og:description", content: clip(description) }]
			: []),
		{ property: "og:url", content: url },
		{ property: "og:type", content: seo.type ?? "website" },
		{ property: "og:site_name", content: siteName },
		{ property: "og:locale", content: "id_ID" },
	);
	if (image) {
		meta.push(
			{ property: "og:image", content: `${origin}${image.url}` },
			{ property: "og:image:width", content: String(image.width) },
			{
				property: "og:image:alt",
				content: seo.image?.alt?.trim() || seo.title,
			},
		);
	}
	meta.push({
		name: "twitter:card",
		content: image ? "summary_large_image" : "summary",
	});
	if (seo.noindex) meta.push({ name: "robots", content: "noindex" });

	return {
		meta,
		links: [
			{ rel: "canonical", href: url },
			icon(village),
			{
				rel: "alternate",
				type: "application/rss+xml",
				title: `Berita ${siteName}`,
				href: "/rss.xml",
			},
		],
		scripts: (seo.jsonLd ?? []).map(jsonLdScript),
	};
}

// For a route whose loader threw notFound(): no canonical, never indexed.
export function notFoundHead(village: SeoVillage | null): Head {
	const title = village
		? `Halaman tidak ditemukan · Desa ${village.name}`
		: "Halaman tidak ditemukan";
	return {
		meta: [{ title }, { name: "robots", content: "noindex" }],
		links: [icon(village)],
		scripts: [],
	};
}

// For the site before its Village exists, answered with 503: its own title,
// never indexed, nothing that names or links a site that does not exist.
export function unpreparedHead(): Head {
	return {
		meta: [
			{ title: "Situs desa belum disiapkan" },
			{ name: "robots", content: "noindex" },
		],
		links: [icon(null)],
		scripts: [],
	};
}
