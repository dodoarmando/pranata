import type { MediaRef, VillageProfile } from "@/api/public/model";
import { SiteMenu } from "@/components/site/menu";
import { pickVariant } from "@/lib/media";
import { summariseOfficeHours } from "@/lib/office-hours";
import { regencyLabel } from "@/lib/region-labels";
import type { MenuEntry } from "@/lib/site/menu";
import { zoneAbbreviation } from "@/lib/zone";

// Two letters for the round mark when the Village has no logo: the first
// letters of the first two words, or the first two of a one-word name.
function initials(name: string): string {
	const words = name.trim().split(/\s+/).filter(Boolean);
	const [first = "", second] = words;
	return (second ? `${first[0]}${second[0]}` : first.slice(0, 2)).toUpperCase();
}

// The Village's logo, or its initials on the primary colour. Decorative: the
// Village's name always stands beside it.
export function VillageMark({
	name,
	logo,
}: Readonly<{ name: string; logo: MediaRef | null | undefined }>) {
	const variant = logo ? pickVariant(logo.variants, 96) : undefined;
	if (variant) {
		return (
			<img
				src={variant.url}
				alt=""
				width={44}
				height={44}
				className="site-mark"
			/>
		);
	}
	return (
		<span aria-hidden="true" className="site-mark">
			{initials(name)}
		</span>
	);
}

// "Senin–Kamis 08.00–15.00, Jumat 08.00–11.00 WIB", or null without hours.
export function officeHoursLine(village: VillageProfile): string | null {
	const summary = summariseOfficeHours(village.settings.office_hours);
	return summary ? `${summary} ${zoneAbbreviation(village.time_zone)}` : null;
}

type SiteHeaderProps = { village: VillageProfile; menu: MenuEntry[] };

export function SiteHeader({ village, menu }: SiteHeaderProps) {
	const { name, regency, province, settings } = village;
	const hours = officeHoursLine(village);

	return (
		<>
			<div className="site-topbar">
				<div className="site-wrap">
					<span>Situs Resmi Pemerintah Desa {name}</span>
					{hours ? <span>Pelayanan: {hours}</span> : null}
				</div>
			</div>
			<header className="site-header">
				<div className="site-wrap site-bar">
					<a href="/" className="site-brand">
						<VillageMark name={name} logo={settings.logo} />
						<span>
							<strong>Desa {name}</strong>
							<small>
								{regencyLabel(regency)}, {province}
							</small>
						</span>
					</a>
					<SiteMenu
						menu={menu}
						hours={hours}
						serviceUrl={settings.service_url ?? null}
					/>
				</div>
			</header>
		</>
	);
}
