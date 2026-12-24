import type { PublicNewsSummary } from "@/api/public/model";
import { MediaImage } from "@/components/site/media-image";
import { longDate } from "@/lib/site/format";

type NewsCardProps = {
	post: PublicNewsSummary;
	zone: string;
	// The rendered width of the cover, for `srcset`.
	sizes: string;
	// The heading level under the page's own outline.
	level: 2 | 3;
	// Show the excerpt.
	excerpt?: boolean;
};

// One News Post as one link: the home page's, the news list's and the ones
// beside an article. Without a cover its text takes the whole width, so a
// missing photo leaves no hole.
export function NewsCard({ post, zone, sizes, level, excerpt }: NewsCardProps) {
	const Heading = level === 2 ? "h2" : "h3";
	return (
		<a href={`/berita/${post.slug}`} className="site-news">
			{post.cover ? <MediaImage media={post.cover} sizes={sizes} /> : null}
			<div>
				<time dateTime={post.published_at}>
					{longDate(post.published_at, zone)}
				</time>
				<Heading>{post.title}</Heading>
				{excerpt ? <p>{post.excerpt}</p> : null}
			</div>
		</a>
	);
}
