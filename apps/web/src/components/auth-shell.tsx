import { ArrowLeftIcon } from "lucide-react";
import type { ReactNode } from "react";
import { useVillage, VillageMark } from "@/admin/village-mark";
import { LoginCarousel, type Slide } from "@/components/login-carousel";

// Static scene for the sign-in side panel. Real village photos can replace it
// once the village has uploaded some.
function Scene() {
	return (
		<svg
			aria-hidden="true"
			viewBox="0 0 800 600"
			preserveAspectRatio="xMidYMid slice"
			className="absolute inset-0 size-full"
		>
			<defs>
				<linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
					<stop offset="0" stopColor="#bfdce4" />
					<stop offset="1" stopColor="#e8e3c6" />
				</linearGradient>
			</defs>
			<rect width="800" height="600" fill="url(#sky)" />
			<circle cx="620" cy="150" r="52" fill="#fff3c4" opacity="0.9" />
			<path
				d="M0 360 Q160 280 320 340 T640 320 T800 350 V600 H0Z"
				fill="#8fb996"
			/>
			<path d="M0 420 Q200 350 400 410 T800 400 V600 H0Z" fill="#5f9d7a" />
			<path d="M0 490 Q220 440 420 480 T800 470 V600 H0Z" fill="#006d4b" />
		</svg>
	);
}

// The frame of the screens outside the admin itself: sign-in, an Access Link
// and the Setup Wizard.
export function AuthShell({
	title,
	subtitle,
	slides,
	children,
}: Readonly<{
	title: string;
	subtitle: string;
	// Replaces the built-in slides of the side panel.
	slides?: readonly Slide[];
	children: ReactNode;
}>) {
	return (
		<div className="flex min-h-dvh text-xs/relaxed">
			<section
				aria-label="Galeri"
				className="relative hidden flex-1 flex-col overflow-hidden p-8 text-white lg:flex"
			>
				<Scene />
				<div className="pointer-events-none absolute inset-0 z-10 bg-linear-to-b from-black/50 via-transparent to-black/70" />
				<LoginCarousel slides={slides} />
			</section>
			<main
				id="konten"
				className="flex flex-1 flex-col gap-10 px-5 py-6 sm:px-8"
			>
				<div className="flex items-center gap-2">
					<VillageMark village={useVillage()} />
				</div>
				<div className="mx-auto w-full max-w-sm flex-1 content-center">
					<header className="mb-6 grid gap-1">
						<h1 className="text-xl font-medium tracking-tight">{title}</h1>
						<p className="text-muted-foreground">{subtitle}</p>
					</header>
					{children}
				</div>
				<footer className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
					{/* A document load: the public site is served whole by the server. */}
					<a
						href="/"
						className="inline-flex items-center gap-1.5 font-medium underline-offset-4 hover:underline"
					>
						<ArrowLeftIcon aria-hidden="true" className="size-4" />
						Kembali ke situs desa
					</a>
					<span className="text-muted-foreground">Dikelola dengan Pranata</span>
				</footer>
			</main>
		</div>
	);
}
