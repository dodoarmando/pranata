import { ArrowLeftIcon } from "lucide-react";
import type { ReactNode } from "react";
import {
	useVillage,
	useVillageColour,
	VillageMark,
} from "@/admin/village-mark";
import { LoginCarousel, type Slide } from "@/components/login-carousel";

// The ground of the side panel until the village has uploaded photos: the
// plaited strips of the public site, in the Village's colour.
function Weave() {
	return (
		<span
			aria-hidden="true"
			className="absolute inset-0 before:absolute before:inset-0 before:bg-white/12 before:mask-(--weave-a) after:absolute after:inset-0 after:bg-white/6 after:mask-(--weave-b)"
		/>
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
	useVillageColour();
	return (
		<div className="flex min-h-dvh text-sm/relaxed">
			<section
				aria-label="Galeri"
				className="relative hidden flex-1 flex-col overflow-hidden bg-deep p-8 text-white lg:flex"
			>
				<Weave />
				<div className="pointer-events-none absolute inset-0 z-10 bg-linear-to-b from-black/40 via-transparent to-black/50" />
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
						<h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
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
