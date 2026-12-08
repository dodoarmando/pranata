import type { MediaRef, VillageProfile } from "@/api/public/model";
import { SiteMenu } from "@/components/site/menu";
import { pickVariant } from "@/lib/media";
import { summariseOfficeHours } from "@/lib/office-hours";
import type { MenuEntry } from "@/lib/site/menu";
import { zoneAbbreviation } from "@/lib/village-time";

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
				className="size-10 shrink-0 rounded-full object-cover md:size-11"
			/>
		);
	}
	return (
		<span
			aria-hidden="true"
			className="grid size-10 shrink-0 place-items-center rounded-full bg-primary text-[0.8125rem] font-bold text-primary-foreground md:size-11 md:text-[0.9375rem]"
		>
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
			<div className="site-topbar hidden text-[0.8125rem] md:block">
				<div className="mx-auto flex w-[min(100%-4rem,75rem)] items-center justify-between gap-6 py-2">
					<span>Situs Resmi Pemerintah Desa {name}</span>
					{hours ? (
						<span className="hidden xl:inline">Pelayanan: {hours}</span>
					) : null}
				</div>
			</div>
			<header className="site-header">
				<div className="mx-auto flex min-h-16 w-[min(100%-2rem,75rem)] items-center justify-between gap-3 py-2 md:min-h-19 md:w-[min(100%-4rem,75rem)] lg:gap-6">
					<a href="/" className="flex min-w-0 items-center gap-3 rounded-lg">
						<VillageMark name={name} logo={settings.logo} />
						<span className="min-w-0 leading-tight break-words">
							<strong className="block text-[1.0625rem] md:text-[1.1875rem]">
								Desa {name}
							</strong>
							<small className="block text-xs text-muted-foreground md:text-[0.8125rem]">
								Kab. {regency}, {province}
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
