import type { MediaRef } from "@/api/public/model";

type MediaImageProps = {
	media: MediaRef;
	// The rendered width, for the browser to pick a variant from `srcset`.
	sizes: string;
	alt?: string;
	// The page's main image (LCP): fetched at once and first.
	eager?: boolean;
	className?: string;
};

// The widest variant of an image.
export function largestVariant(media: MediaRef) {
	return media.variants.reduce<MediaRef["variants"][number] | undefined>(
		(best, v) => (!best || v.width > best.width ? v : best),
		undefined,
	);
}

// A public image with every WebP variant in `srcset`. Lazy unless `eager`.
export function MediaImage({
	media,
	sizes,
	alt = "",
	eager,
	className,
}: MediaImageProps) {
	const variants = [...media.variants].sort((a, b) => a.width - b.width);
	const largest = variants.at(-1);
	if (!largest) return null;
	return (
		<img
			src={largest.url}
			srcSet={variants.map((v) => `${v.url} ${v.width}w`).join(", ")}
			sizes={sizes}
			alt={alt}
			loading={eager ? undefined : "lazy"}
			fetchPriority={eager ? "high" : undefined}
			decoding="async"
			className={className}
		/>
	);
}
