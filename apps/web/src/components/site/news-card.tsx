import type { PublicNewsSummary } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { longDate } from "@/lib/site/format";

type NewsCardProps = {
	post: PublicNewsSummary;
	zone: string;
	// The rendered width of the cover, for `srcset`.
	sizes: string;
	// Show the excerpt.
	excerpt?: boolean;
};

// One News Post as a link card: the home page's and the news list's.
export function NewsCard({ post, zone, sizes, excerpt }: NewsCardProps) {
	return (
		<a href={`/berita/${post.slug}`} className="home-card">
			{post.cover ? <MediaImage media={post.cover} sizes={sizes} /> : null}
			<div>
				<time dateTime={post.published_at}>
					{longDate(post.published_at, zone)}
				</time>
				<h3>{post.title}</h3>
				{excerpt ? <p>{post.excerpt}</p> : null}
			</div>
		</a>
	);
}
