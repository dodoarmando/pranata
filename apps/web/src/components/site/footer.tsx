import type { SocialKind, VillageProfile } from "@/api/public/model";
import { VillageMark } from "@/components/site/header";
import {
	IconExternal,
	IconMail,
	IconPhone,
	IconPin,
} from "@/components/site/icons";
import { groupOfficeHours } from "@/lib/office-hours";
import { zoneAbbreviation } from "@/lib/village-time";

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

const HEADING = "mb-3.5 text-[0.9375rem] font-semibold text-white";
const LINK = "hover:text-white hover:underline";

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
		`Kab. ${regency}`,
		`${province}${office.postal_code ? ` ${office.postal_code}` : ""}`,
	]
		.filter(Boolean)
		.join(", ");

	return (
		<footer className="site-footer text-sm">
			<div className="mx-auto w-[min(100%-2rem,75rem)] md:w-[min(100%-4rem,75rem)]">
				<div className="grid gap-8 pt-12 pb-10 md:grid-cols-2 md:gap-x-10 md:pt-16 lg:grid-cols-4">
					<div>
						<div className="mb-3.5 flex items-center gap-3">
							<VillageMark name={name} logo={settings.logo} />
							<strong className="text-[1.0625rem] text-white">
								Pemerintah Desa {name}
							</strong>
						</div>
						<ul className="grid gap-3">
							<li className="flex items-start gap-2.5">
								<IconPin className="site-footer-icon" />
								<address className="not-italic">{place}</address>
							</li>
							{office.phone ? (
								<li className="flex items-start gap-2.5">
									<IconPhone className="site-footer-icon" />
									<a
										href={`tel:${office.phone.replace(/[^\d+]/g, "")}`}
										className={LINK}
									>
										{office.phone}
									</a>
								</li>
							) : null}
							{office.email ? (
								<li className="flex items-start gap-2.5">
									<IconMail className="site-footer-icon" />
									<a
										href={`mailto:${office.email}`}
										className={`${LINK} break-all`}
									>
										{office.email}
									</a>
								</li>
							) : null}
						</ul>
						{settings.social_links.length > 0 ? (
							<ul className="mt-4 flex flex-wrap gap-x-4 gap-y-2">
								{settings.social_links.map((link) => (
									<li key={link.kind}>
										<a
											href={link.url}
											target="_blank"
											rel="noopener"
											className={LINK}
										>
											{SOCIAL_LABELS[link.kind]}
										</a>
									</li>
								))}
							</ul>
						) : null}
					</div>
					{hours.length > 0 ? (
						<div>
							<h2 className={HEADING}>Jam pelayanan</h2>
							<dl className="grid gap-2.5">
								{hours.map((run) => (
									<div key={run.days} className="flex justify-between gap-3">
										<dt>{run.days}</dt>
										<dd className="font-medium text-white">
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
						<h2 className={HEADING}>Jelajahi</h2>
						<ul className="grid gap-2">
							{EXPLORE.map((link) => (
								<li key={link.to}>
									<a href={link.to} className={LINK}>
										{link.label}
									</a>
								</li>
							))}
						</ul>
					</nav>
					{settings.service_url ? (
						<div>
							<h2 className={HEADING}>Layanan desa</h2>
							<p className="mb-3.5">
								Pengajuan surat dan layanan administrasi kini bisa dilakukan
								secara daring.
							</p>
							<a
								href={settings.service_url}
								target="_blank"
								rel="noopener"
								className="site-btn inline-flex min-h-11 items-center gap-2 rounded-lg bg-white px-4 font-medium text-primary [&_svg]:size-4"
							>
								Buka Layanan Desa <IconExternal />
							</a>
						</div>
					) : null}
				</div>
				<div className="site-footer-bottom flex flex-col gap-2 border-t pt-6 pb-8 text-[0.8125rem] md:flex-row md:justify-between">
					<span>
						© {new Date().getFullYear()} Pemerintah Desa {name}
					</span>
					<span>Dikelola dengan Pranata</span>
				</div>
			</div>
		</footer>
	);
}
