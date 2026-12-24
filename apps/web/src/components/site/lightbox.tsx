import { type TouchEvent, useEffect, useRef, useState } from "react";
import type { PublicPhoto } from "@/api/public/model";
import { IconArrow } from "@/components/site/icons/arrow";
import { IconClose } from "@/components/site/icons/close";
import { IconLeft } from "@/components/site/icons/left";
import { SiteButton, SiteDialog } from "@/components/ui/site";
import { pickVariant } from "@/lib/media";

// How far a finger travels before it is a swipe, in CSS pixels.
const SWIPE = 40;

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

	// A swipe to the side turns the page, as in a phone's own gallery. One that
	// is mostly up or down stays a scroll.
	const from = useRef<{ x: number; y: number } | null>(null);
	const onTouchStart = ({ touches }: TouchEvent) => {
		const touch = touches.item(0);
		from.current =
			touch && touches.length === 1
				? { x: touch.clientX, y: touch.clientY }
				: null;
	};
	const onTouchEnd = ({ changedTouches }: TouchEvent) => {
		const touch = changedTouches.item(0);
		if (!from.current || !touch) return;
		const x = touch.clientX - from.current.x;
		const y = touch.clientY - from.current.y;
		from.current = null;
		if (Math.abs(x) > SWIPE && Math.abs(x) > 2 * Math.abs(y)) {
			go(x < 0 ? 1 : -1);
		}
	};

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
				<figure onTouchStart={onTouchStart} onTouchEnd={onTouchEnd}>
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
