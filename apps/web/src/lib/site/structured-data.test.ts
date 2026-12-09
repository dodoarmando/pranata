import { describe, expect, it } from "@rstest/core";
import type { PublicEvent, PublicNewsPost } from "@/api/public/model";
import { articleJsonLd, eventJsonLd } from "./structured-data";

const POST: PublicNewsPost = {
	category: { id: "c1", name: "Pertanian" },
	cover: {
		id: "m1",
		variants: [
			{ url: "/media/a-480.webp", width: 480 },
			{ url: "/media/a-1200.webp", width: 1200 },
		],
	},
	cover_caption: null,
	html: "<p>Isi</p>",
	published_at: "2026-12-08T03:00:00+07:00",
	slug: "judul",
	title: "Judul & kabar",
	updated_at: "2026-12-09T10:30:00Z",
};

const EVENT: PublicEvent = {
	cancelled: false,
	category: { id: "c1", name: "Umum" },
	ends_at: "2026-12-20T11:00:00+07:00",
	html: "<p>Isi</p>",
	location: "Balai Desa",
	published_at: "2026-12-01T00:00:00Z",
	slug: "rapat",
	starts_at: "2026-12-20T09:00:00+07:00",
	title: "Rapat",
	updated_at: "2026-12-01T00:00:00Z",
};

describe("articleJsonLd", () => {
	it("article has iso dates and absolute image", () => {
		const url = "https://desa.example/berita/judul";
		const ld = articleJsonLd(POST, url, "Contoh") as Record<string, unknown>;
		expect(ld["@context"]).toBe("https://schema.org");
		expect(ld["@type"]).toBe("NewsArticle");
		expect(ld.headline).toBe("Judul & kabar");
		expect(ld.datePublished).toBe("2026-12-07T20:00:00.000Z");
		expect(ld.dateModified).toBe("2026-12-09T10:30:00.000Z");
		expect(ld.image).toEqual(["https://desa.example/media/a-1200.webp"]);
		expect(ld.mainEntityOfPage).toBe(url);
		expect(ld.publisher).toEqual({
			"@type": "Organization",
			name: "Desa Contoh",
		});
	});

	it("leaves the image out without a cover", () => {
		const ld = articleJsonLd(
			{ ...POST, cover: null },
			"https://desa.example/berita/judul",
			"Contoh",
		);
		expect(ld).not.toHaveProperty("image");
	});
});

describe("eventJsonLd", () => {
	it("names the place and is scheduled", () => {
		const ld = eventJsonLd(EVENT, "https://desa.example/agenda/rapat") as {
			[key: string]: unknown;
		};
		expect(ld["@type"]).toBe("Event");
		expect(ld.eventStatus).toBe("https://schema.org/EventScheduled");
		expect(ld.location).toEqual({ "@type": "Place", name: "Balai Desa" });
		expect(ld.startDate).toBe("2026-12-20T02:00:00.000Z");
	});

	it("marks a cancelled event", () => {
		const ld = eventJsonLd(
			{ ...EVENT, cancelled: true },
			"https://desa.example/agenda/rapat",
		) as { eventStatus: string };
		expect(ld.eventStatus).toBe("https://schema.org/EventCancelled");
	});
});
