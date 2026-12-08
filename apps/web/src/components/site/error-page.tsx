import { useLocation } from "@tanstack/react-router";

const SKIP_LINK =
	"sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-4 focus:z-50 focus:rounded-sm focus:bg-primary focus:px-4 focus:py-2 focus:text-primary-foreground";
const LINK =
	"inline-flex min-h-11 items-center rounded-lg border border-border bg-background px-4 font-medium text-foreground hover:bg-muted";

// A skip link and the brand line, shared by the error page and the "village
// not prepared" page: neither has a village to name.
export function BareSiteHeader() {
	return (
		<>
			<a href="#konten" className={SKIP_LINK}>
				Langsung ke konten
			</a>
			<header className="border-b bg-background">
				<div className="mx-auto flex min-h-16 w-[min(100%-2rem,75rem)] items-center py-2">
					<p className="text-lg font-semibold">Situs desa</p>
				</div>
			</header>
		</>
	);
}

// Shown when a page cannot be rendered (the API is down or slow). It needs no
// loader data, so it works whatever failed. Start answers it with status 500.
export function ErrorPage() {
	const href = useLocation({ select: (location) => location.href });
	return (
		<>
			<BareSiteHeader />
			<main id="konten" className="mx-auto w-[min(100%-2rem,40rem)] py-16">
				<h1 className="text-2xl font-semibold">
					Maaf, halaman ini sedang tidak dapat dimuat.
				</h1>
				<p className="mt-3 text-muted-foreground">
					Coba muat ulang beberapa saat lagi.
				</p>
				<p className="mt-6 flex flex-wrap gap-3">
					<a href={href} className={LINK}>
						Muat ulang
					</a>
					<a href="/" className={LINK}>
						Kembali ke beranda
					</a>
				</p>
			</main>
		</>
	);
}
