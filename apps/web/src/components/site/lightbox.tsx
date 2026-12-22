import { useEffect, useState } from "react";
import type { PublicPhoto } from "@/api/public/model";
import { IconArrow } from "@/components/site/icons/arrow";
import { IconClose } from "@/components/site/icons/close";
import { IconLeft } from "@/components/site/icons/left";
import { SiteButton, SiteDialog } from "@/components/ui/site";
import { pickVariant } from "@/lib/media";

type LightboxProps = {
	photos: PublicPhoto[];
	// The index of the photo it opens at.
	start: number;
	open: boolean;
	onClose: () => void;
};

// A modal view of an Album's photos with previous and next buttons and the
// arrow keys. It is loaded on demand, when a photo is clicked (D-08); the
// dialog gives focus back to the photo link on close.
export function Lightbox({ photos, start, open, onClose }: LightboxProps) {
	const [index, setIndex] = useState(start);
	const last = photos.length - 1;
	const go = (step: number) =>
		setIndex((i) => Math.min(last, Math.max(0, i + step)));

	useEffect(() => {
		if (!open) return;
		const onKey = (event: KeyboardEvent) => {
			if (event.key === "ArrowLeft") setIndex((i) => Math.max(0, i - 1));
			if (event.key === "ArrowRight") setIndex((i) => Math.min(last, i + 1));
		};
		document.addEventListener("keydown", onKey);
		return () => document.removeEventListener("keydown", onKey);
	}, [open, last]);

	const photo = photos[index];
	const image = photo
		? pickVariant(photo.photo.variants, Number.POSITIVE_INFINITY)
		: undefined;
	return (
		<SiteDialog
			open={open}
			onClose={onClose}
			label="Foto"
			className="site-lightbox"
		>
			{photo && image ? (
				<figure>
					{/* A new element per photo, so the previous one never shows while the
					    next loads. */}
					<img
						key={image.url}
						src={image.url}
						alt={photo.caption ?? photo.photo.alt ?? ""}
					/>
					{photo.caption ? <figcaption>{photo.caption}</figcaption> : null}
				</figure>
			) : null}
			<div className="site-lightbox-bar">
				<SiteButton
					variant="icon"
					aria-label="Foto sebelumnya"
					disabled={index === 0}
					onClick={() => go(-1)}
				>
					<IconLeft />
				</SiteButton>
				<span aria-live="polite">
					{index + 1} dari {photos.length}
				</span>
				<SiteButton
					variant="icon"
					aria-label="Foto berikutnya"
					disabled={index === last}
					onClick={() => go(1)}
				>
					<IconArrow />
				</SiteButton>
				<SiteButton variant="icon" aria-label="Tutup" onClick={onClose}>
					<IconClose />
				</SiteButton>
			</div>
		</SiteDialog>
	);
}
