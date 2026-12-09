import { IconSearch } from "@/components/site/icons/search";
import { PageHero } from "@/components/site/page-hero";
import { SiteButton, SiteInput } from "@/components/ui/site";

const LINKS = [
	{ label: "Beranda", to: "/" },
	{ label: "Berita", to: "/berita" },
	{ label: "Kontak", to: "/kontak" },
];

const LINK =
	"site-btn inline-flex min-h-11 items-center rounded-lg border border-border bg-background px-4 font-medium text-foreground hover:bg-muted";

// The 404 page. The site layout shows it for an unknown address, and the
// router for a route outside the layout. It needs no loader data.
export function NotFound() {
	return (
		<>
			<PageHero
				title="Halaman tidak ditemukan"
				crumbs={[
					{ label: "Beranda", to: "/" },
					{ label: "Halaman tidak ditemukan" },
				]}
				lead="Alamat yang Anda buka tidak ada atau sudah dipindahkan."
			/>
			<div className="mx-auto grid w-[min(100%-2rem,75rem)] gap-8 pb-16 md:w-[min(100%-4rem,75rem)]">
				<search className="max-w-xl">
					<form action="/cari" method="get" className="grid gap-2">
						<label htmlFor="cari-404" className="font-medium">
							Cari di situs desa
						</label>
						<div className="flex gap-2">
							<SiteInput
								id="cari-404"
								type="search"
								name="q"
								placeholder="Ketik kata kunci…"
							/>
							<SiteButton type="submit">
								<IconSearch />
								Cari
							</SiteButton>
						</div>
					</form>
				</search>
				<nav aria-label="Halaman utama">
					<ul className="flex flex-wrap gap-3">
						{LINKS.map((link) => (
							<li key={link.to}>
								<a href={link.to} className={LINK}>
									{link.label}
								</a>
							</li>
						))}
					</ul>
				</nav>
			</div>
		</>
	);
}
