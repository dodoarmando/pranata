import type { PublicAnnouncementSummary } from "@/api/public/model";
import { IconArrow, IconMegaphone } from "@/components/site/icons";

// The first Announcement in effect, under the hero.
export function AnnouncementBar({
	item,
}: Readonly<{ item: PublicAnnouncementSummary | null }>) {
	if (!item) return null;
	return (
		<section className="home-announce" aria-labelledby="pengumuman-judul">
			<div className="site-wrap">
				<h2 id="pengumuman-judul">
					<IconMegaphone />
					Pengumuman
				</h2>
				<a href={`/pengumuman/${item.slug}`}>{item.title}</a>
				<a href="/pengumuman" className="home-more">
					Semua pengumuman
					<IconArrow />
				</a>
			</div>
		</section>
	);
}
