import type { PublicAnnouncementSummary } from "@/api/public/model";
import { longDate } from "@/lib/site/format";

// The first Announcement in effect, beside the plaque.
export function AnnouncementBar({
	item,
}: Readonly<{ item: PublicAnnouncementSummary | null }>) {
	if (!item) return null;
	return (
		<section className="home-announce" aria-labelledby="pengumuman-judul">
			<h2 id="pengumuman-judul" className="site-display">
				Pengumuman
			</h2>
			<a href={`/pengumuman/${item.slug}`}>{item.title}</a>
			<p>Berlaku sampai {longDate(item.ends_on, "UTC")}</p>
			<a href="/pengumuman" className="site-more">
				Semua pengumuman
			</a>
		</section>
	);
}
