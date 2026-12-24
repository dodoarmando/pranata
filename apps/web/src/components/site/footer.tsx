import type { SocialKind, VillageProfile } from "@/api/public/model";
import { VillageMark } from "@/components/site/header";
import { IconExternal } from "@/components/site/icons/external";
import { IconMail } from "@/components/site/icons/mail";
import { IconPhone } from "@/components/site/icons/phone";
import { IconPin } from "@/components/site/icons/pin";
import { IconWhatsapp } from "@/components/site/icons/whatsapp";
import { groupOfficeHours } from "@/lib/office-hours";
import { regencyLabel } from "@/lib/region-labels";
import { telHref, whatsappHref } from "@/lib/site/contact";
import { zoneAbbreviation } from "@/lib/zone";

const SOCIAL_LABELS: Record<SocialKind, string> = {
	facebook: "Facebook",
	instagram: "Instagram",
	youtube: "YouTube",
	tiktok: "TikTok",
	x: "X",
};

// The prototype's nine links.
const EXPLORE = [
	{ label: "Profil Desa", to: "/profil" },
	{ label: "Pemerintahan", to: "/pemerintahan" },
	{ label: "APBDes", to: "/apbdes" },
	{ label: "Berita", to: "/berita" },
	{ label: "Pengumuman", to: "/pengumuman" },
	{ label: "Agenda Kegiatan", to: "/agenda" },
	{ label: "Galeri", to: "/galeri" },
	{ label: "Dokumen", to: "/dokumen" },
	{ label: "Kontak Penting", to: "/kontak" },
];

export function SiteFooter({ village }: Readonly<{ village: VillageProfile }>) {
	const { name, district, regency, province, settings } = village;
	const { office } = settings;
	const zone = zoneAbbreviation(village.time_zone);
	const hours = settings.office_hours.length
		? groupOfficeHours(settings.office_hours)
		: [];
	const place = [
		office.address,
		`Kec. ${district}`,
		regencyLabel(regency),
		`${province}${office.postal_code ? ` ${office.postal_code}` : ""}`,
	]
		.filter(Boolean)
		.join(", ");

	return (
		<footer className="site-footer">
			<div className="site-wrap">
				<div className="site-footer-cols">
					<div>
						<div className="site-footer-brand">
							<VillageMark name={name} logo={settings.logo} />
							<strong>Pemerintah Desa {name}</strong>
						</div>
						<ul className="site-contact">
							<li>
								<IconPin />
								<address>{place}</address>
							</li>
							{office.phone ? (
								<li>
									<IconPhone />
									<a href={telHref(office.phone)}>{office.phone}</a>
								</li>
							) : null}
							{office.whatsapp ? (
								<li>
									<IconWhatsapp />
									<a
										href={whatsappHref(office.whatsapp)}
										target="_blank"
										rel="noopener"
									>
										{office.whatsapp} (WhatsApp)
									</a>
								</li>
							) : null}
							{office.email ? (
								<li>
									<IconMail />
									<a href={`mailto:${office.email}`}>{office.email}</a>
								</li>
							) : null}
						</ul>
						{settings.social_links.length > 0 ? (
							<ul className="site-social">
								{settings.social_links.map((link) => (
									<li key={link.kind}>
										<a href={link.url} target="_blank" rel="noopener">
											{SOCIAL_LABELS[link.kind]}
										</a>
									</li>
								))}
							</ul>
						) : null}
					</div>
					{hours.length > 0 ? (
						<div>
							<h2 className="site-display">Jam pelayanan</h2>
							<dl className="site-hours">
								{hours.map((run) => (
									<div key={run.days}>
										<dt>{run.days}</dt>
										<dd>
											{run.hours === "Tutup"
												? run.hours
												: `${run.hours} ${zone}`}
										</dd>
									</div>
								))}
							</dl>
						</div>
					) : null}
					<nav aria-label="Tautan situs">
						<h2 className="site-display">Jelajahi</h2>
						<ul className="site-footer-links">
							{EXPLORE.map((link) => (
								<li key={link.to}>
									<a href={link.to}>{link.label}</a>
								</li>
							))}
						</ul>
					</nav>
					{settings.service_url ? (
						<div>
							<h2 className="site-display">Layanan desa</h2>
							<p>
								Pengajuan surat dan layanan administrasi kini bisa dilakukan
								secara daring.
							</p>
							<a
								href={settings.service_url}
								target="_blank"
								rel="noopener"
								className="site-btn site-btn-accent"
							>
								Buka Layanan Desa <IconExternal />
							</a>
						</div>
					) : null}
				</div>
				<div className="site-footer-bottom">
					{/* The browser's year may differ from the cached page's. */}
					<span suppressHydrationWarning>
						© {new Date().getFullYear()} Pemerintah Desa {name}
					</span>
					<span>Dikelola dengan Pranata</span>
				</div>
			</div>
		</footer>
	);
}
