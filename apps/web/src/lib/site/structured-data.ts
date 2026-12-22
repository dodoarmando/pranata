import type { MediaRef, PublicEvent, PublicNewsPost } from "@/api/public/model";
import { pickVariant } from "@/lib/media";

// schema.org JSON-LD for the public pages (D-19). Dates are ISO 8601 in UTC
// and images are absolute, as crawlers read them away from the page.

const iso = (value: string) => new Date(value).toISOString();

function imageUrl(cover: MediaRef | null | undefined, base: string) {
	const largest =
		cover && pickVariant(cover.variants, Number.POSITIVE_INFINITY);
	return largest ? new URL(largest.url, base).href : null;
}

export function articleJsonLd(
	post: PublicNewsPost,
	url: string,
	village: string,
): object {
	const image = imageUrl(post.cover, url);
	return {
		"@context": "https://schema.org",
		"@type": "NewsArticle",
		headline: post.title,
		datePublished: iso(post.published_at),
		dateModified: iso(post.updated_at),
		mainEntityOfPage: url,
		...(image ? { image: [image] } : {}),
		publisher: { "@type": "Organization", name: `Desa ${village}` },
	};
}

export function eventJsonLd(event: PublicEvent, url: string): object {
	const image = imageUrl(event.cover, url);
	return {
		"@context": "https://schema.org",
		"@type": "Event",
		name: event.title,
		startDate: iso(event.starts_at),
		endDate: iso(event.ends_at),
		eventStatus: event.cancelled
			? "https://schema.org/EventCancelled"
			: "https://schema.org/EventScheduled",
		eventAttendanceMode: "https://schema.org/OfflineEventAttendanceMode",
		location: { "@type": "Place", name: event.location },
		url,
		...(image ? { image: [image] } : {}),
	};
}
