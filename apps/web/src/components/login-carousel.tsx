import { ChevronLeftIcon, ChevronRightIcon } from "lucide-react";
import { type KeyboardEvent, useState } from "react";
import type { SignInPhoto } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { pickVariant } from "@/lib/media";
import { cn } from "@/lib/utils";

export interface Slide {
	// Tells slides with the same tab apart.
	id?: string;
	tab: string;
	title: string;
	description: string;
	image?: { src: string; srcset?: string };
}

// The built-in product slides, shown while no published Album has a photo.
// Photos from published Albums replace them.
const SLIDES: readonly Slide[] = [
	{
		tab: "Profil",
		title: "Profil desa dalam satu tempat",
		description: "Perbarui gambaran umum dan foto desa kapan saja.",
	},
	{
		tab: "Ponsel",
		title: "Bisa dari ponsel",
		description:
			"Tulis dan unggah foto langsung dari lapangan, juga saat sinyal lemah.",
	},
	{
		tab: "Akses",
		title: "Setiap orang punya perannya",
		description:
			"Administrator mengatur siapa boleh menulis, menerbitkan, atau mengelola data.",
	},
];

// The width the panel shows a photo at.
const PHOTO_WIDTH = 960;

// One slide per photo of the sign-in carousel, captioned with its Album's
// title and showing the variant nearest 960 px. A photo without variants, or
// one that repeats an earlier slide, is left out.
export function photoSlides(photos: readonly SignInPhoto[]): Slide[] {
	const seen = new Set<string>();
	return photos.flatMap(({ photo, caption }) => {
		const variant = pickVariant(photo.variants, PHOTO_WIDTH);
		if (!variant || seen.has(photo.id)) return [];
		seen.add(photo.id);
		return [
			{
				id: photo.id,
				tab: caption,
				title: caption,
				description: "",
				image: { src: variant.url },
			},
		];
	});
}

// Moves `delta` slides from `current`, wrapping around both ends.
export function step(current: number, delta: number, count: number): number {
	return (((current + delta) % count) + count) % count;
}

// ArrowRight is one slide forward, ArrowLeft one back; any other key is 0.
export function keyDelta(key: string): number {
	if (key === "ArrowRight") return 1;
	if (key === "ArrowLeft") return -1;
	return 0;
}

const onDark =
	"text-white/70 hover:text-white data-active:text-white group-data-[variant=line]/tabs-list:data-active:after:bg-white";

// Slides change only on user action: nothing moves on its own (WCAG 2.2.2).
export function LoginCarousel({
	slides = SLIDES,
}: Readonly<{ slides?: readonly Slide[] }>) {
	const [current, setCurrent] = useState(0);
	const slide = slides[current];
	const go = (delta: number) =>
		setCurrent((c) => step(c, delta, slides.length));
	if (!slide) return null;
	const imageSlides = slides.some((s) => s.image);

	// The tabs move themselves with the arrow keys; this covers focus anywhere
	// else in the carousel, such as its arrow buttons.
	const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
		const delta = keyDelta(event.key);
		if (delta === 0 || (event.target as Element).closest('[role="tab"]')) {
			return;
		}
		event.preventDefault();
		go(delta);
	};

	return (
		<>
			{imageSlides ? <SlideImages slides={slides} current={current} /> : null}
			<section
				aria-roledescription="carousel"
				aria-label="Sorotan Pranata"
				onKeyDown={onKeyDown}
				className="relative z-20 flex flex-1 flex-col justify-between"
			>
				<Tabs
					value={current}
					onValueChange={(value) => setCurrent(Number(value))}
				>
					<TabsList
						variant="line"
						aria-label="Tema foto"
						activateOnFocus
						className="h-auto w-full flex-wrap justify-start gap-6 p-0"
					>
						{slides.map((s, i) => (
							<TabsTrigger
								key={s.id ?? s.tab}
								value={i}
								className={cn("flex-none px-0", onDark)}
							>
								{s.tab}
							</TabsTrigger>
						))}
					</TabsList>
				</Tabs>
				<div>
					<div aria-live="polite" className="max-w-lg">
						<h2 className="mb-3 text-3xl font-medium">{slide.title}</h2>
						{slide.description ? (
							<p className="text-lg text-white/90">{slide.description}</p>
						) : null}
					</div>
					<div className="mt-6 flex items-center justify-between">
						<div aria-hidden="true" className="flex items-center gap-1.5">
							{slides.map((s, i) => (
								<span
									key={s.id ?? s.tab}
									className={cn(
										"h-1 rounded-full bg-white transition-[width,opacity] motion-reduce:transition-none",
										i === current ? "w-24 opacity-100" : "w-1 opacity-30",
									)}
								/>
							))}
						</div>
						<div className="flex gap-2">
							<Button
								type="button"
								variant="ghost"
								size="icon-lg"
								aria-label="Foto sebelumnya"
								className="rounded-full border-white/20 bg-white/10 text-white hover:bg-white/20 hover:text-white"
								onClick={() => go(-1)}
							>
								<ChevronLeftIcon />
							</Button>
							<Button
								type="button"
								variant="ghost"
								size="icon-lg"
								aria-label="Foto berikutnya"
								className="rounded-full border-white/20 bg-white/10 text-white hover:bg-white/20 hover:text-white"
								onClick={() => go(1)}
							>
								<ChevronRightIcon />
							</Button>
						</div>
					</div>
				</div>
			</section>
		</>
	);
}

// The photos of the slides fill the panel behind the text. Only the first
// loads at once; the others wait until their slide is shown.
function SlideImages({
	slides,
	current,
}: Readonly<{ slides: readonly Slide[]; current: number }>) {
	return slides.map((s, i) =>
		s.image ? (
			<img
				key={s.id ?? s.tab}
				src={s.image.src}
				srcSet={s.image.srcset}
				alt=""
				loading={i === 0 ? "eager" : "lazy"}
				className={cn(
					"absolute inset-0 z-0 size-full object-cover",
					i === current ? "block" : "hidden",
				)}
			/>
		) : null,
	);
}
