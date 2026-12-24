import { Fragment } from "react";
import type { VillageProfile } from "@/api/public/model";
import { officeHoursLine } from "@/components/site/header";
import { IconClock } from "@/components/site/icons/clock";
import { IconPhone } from "@/components/site/icons/phone";
import { IconWhatsapp } from "@/components/site/icons/whatsapp";
import { telHref, whatsappHref } from "@/lib/site/contact";

// When the office is open and how to reach it, on the first screen: what most
// visitors come for. Nothing without hours or a number.
export function OfficeBox({ village }: Readonly<{ village: VillageProfile }>) {
	const { phone, whatsapp } = village.settings.office;
	const hours = officeHoursLine(village);
	if (!hours && !phone && !whatsapp) return null;
	return (
		<section className="home-office" aria-label="Kantor desa">
			{hours ? (
				<p>
					<IconClock />
					<span>
						<strong>Pelayanan kantor desa</strong>
						{/* A line breaks between two runs of days, never inside one. */}
						{hours.split(", ").map((run, index, runs) => (
							<Fragment key={run}>
								<span className="whitespace-nowrap">
									{run}
									{index < runs.length - 1 ? "," : null}
								</span>{" "}
							</Fragment>
						))}
					</span>
				</p>
			) : null}
			{phone || whatsapp ? (
				<div>
					{whatsapp ? (
						<a
							href={whatsappHref(whatsapp)}
							target="_blank"
							rel="noopener"
							className="site-btn site-btn-outline"
						>
							<IconWhatsapp />
							WhatsApp
						</a>
					) : null}
					{phone ? (
						<a href={telHref(phone)} className="site-btn site-btn-outline">
							<IconPhone />
							{phone}
						</a>
					) : null}
				</div>
			) : null}
		</section>
	);
}
