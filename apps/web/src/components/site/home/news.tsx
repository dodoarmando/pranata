import type { PublicNewsSummary } from "@/api/public/model";
import { NewsCard } from "@/components/site/news-card";
import { HomeSection } from "./section";

type LatestNewsProps = { items: PublicNewsSummary[]; zone: string };

// The newest News Posts; the first one large, with its excerpt.
export function LatestNews({ items, zone }: LatestNewsProps) {
	if (!items.length) return null;
	return (
		<HomeSection
			id="berita-judul"
			title="Berita terbaru"
			more={["/berita", "Semua berita"]}
			className="home-muted"
		>
			<ul className="home-news">
				{items.map((post, index) => (
					<li key={post.slug}>
						<NewsCard
							post={post}
							zone={zone}
							sizes={index ? "8rem" : "(min-width: 75rem) 42rem, 100vw"}
							excerpt={!index}
						/>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
