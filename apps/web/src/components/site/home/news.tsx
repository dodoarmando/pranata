import type { PublicNewsSummary } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { longDate } from "@/lib/site/format";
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
						<a href={`/berita/${post.slug}`} className="home-card">
							{post.cover ? (
								<MediaImage
									media={post.cover}
									sizes={index ? "8rem" : "(min-width: 75rem) 42rem, 100vw"}
								/>
							) : null}
							<div>
								<time dateTime={post.published_at}>
									{longDate(post.published_at, zone)}
								</time>
								<h3>{post.title}</h3>
								{index ? null : <p>{post.excerpt}</p>}
							</div>
						</a>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
