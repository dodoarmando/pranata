import type { PublicQuickLink, VillageProfile } from "@/api/public/model";
import { IconSearch } from "@/components/site/icons/search";
import { MediaImage } from "@/components/site/media-image";
import { SiteButton, SiteInput } from "@/components/ui/site";
import { keyed } from "@/lib/site/keys";

type HomeHeroProps = { village: VillageProfile; links: PublicQuickLink[] };

// The top of the home page: the Home Hero's photo, and beside it the Village's
// colour, which frays into plaited strips where the two meet. On that ground
// stand the Home Hero's text, the site search (a GET form, so it works without
// JavaScript) and the Quick Links.
export function HomeHero({ village, links }: HomeHeroProps) {
	const { heading, lead, button, photo } = village.home_hero;
	return (
		<section
			className={photo ? "home-hero has-photo" : "home-hero"}
			aria-labelledby="hero-judul"
		>
			{photo ? (
				<MediaImage media={photo} sizes="100vw" eager className="home-photo" />
			) : null}
			<span className="home-ground" aria-hidden="true" />
			<div className="site-wrap">
				<div className="home-words">
					<p className="home-identity">
						Pemerintah Desa {village.name}
						<span>
							Kecamatan {village.district}, {village.regency}
						</span>
					</p>
					<h1 id="hero-judul" className="site-display">
						{heading || `Desa ${village.name}`}
					</h1>
					{lead ? <p className="home-lead">{lead}</p> : null}
					{button ? (
						<a href={button.target} className="site-more">
							{button.label}
						</a>
					) : null}
					<search>
						<form action="/cari" className="home-search">
							<label htmlFor="cari-beranda" className="sr-only">
								Cari informasi desa
							</label>
							<SiteInput
								id="cari-beranda"
								type="search"
								name="q"
								placeholder="Cari di situs desa…"
							/>
							<SiteButton type="submit">
								<IconSearch />
								Cari
							</SiteButton>
						</form>
					</search>
					{links.length ? (
						<ul className="home-chips">
							{keyed(links, (link) => link.target).map(
								({ key, item: link }) => (
									<li key={key}>
										<a href={link.target}>{link.label}</a>
									</li>
								),
							)}
						</ul>
					) : null}
				</div>
			</div>
		</section>
	);
}
