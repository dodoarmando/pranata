import { Fragment, useEffect, useState } from "react";
import type { VillageProfile } from "@/api/public/model";
import { officeHoursLine } from "@/components/site/header";
import { IconPhone } from "@/components/site/icons/phone";
import { IconWhatsapp } from "@/components/site/icons/whatsapp";
import { type OfficeStatus, officeStatus } from "@/lib/office-status";
import { telHref, whatsappHref } from "@/lib/site/contact";

// Whether the office is open at this minute. Told by the visitor's browser
// once the page has loaded: the HTML is cached (D-12), so the server cannot
// know. Null until then and without office hours.
function useOfficeStatus(village: VillageProfile): OfficeStatus | null {
	const [status, setStatus] = useState<OfficeStatus | null>(null);
	useEffect(() => {
		const update = () =>
			setStatus(
				officeStatus(
					village.settings.office_hours,
					village.time_zone,
					new Date(),
				),
			);
		update();
		const timer = setInterval(update, 60_000);
		return () => clearInterval(timer);
	}, [village]);
	return status;
}

// Whether the office is open and how to reach it, on the first screen: what
// most visitors come for. Nothing without hours or a number.
export function OfficeBox({ village }: Readonly<{ village: VillageProfile }>) {
	const { phone, whatsapp } = village.settings.office;
	const hours = officeHoursLine(village);
	const status = useOfficeStatus(village);
	if (!hours && !phone && !whatsapp) return null;
	return (
		<section className="home-office" aria-labelledby="kantor-judul">
			<h2 id="kantor-judul">Kantor desa</h2>
			{hours ? (
				<>
					<p className="home-status" data-open={status?.open}>
						{status ? (
							<>
								<i aria-hidden="true" />
								<span>
									<strong>{status.open ? "Buka" : "Tutup"}</strong>,{" "}
									{status.next}
								</span>
							</>
						) : null}
					</p>
					<p>
						{/* A line breaks between two runs of days, never inside one. */}
						{hours.split(", ").map((run, index, runs) => (
							<Fragment key={run}>
								<span className="whitespace-nowrap">
									{run}
									{index < runs.length - 1 ? "," : null}
								</span>{" "}
							</Fragment>
						))}
					</p>
				</>
			) : null}
			{phone || whatsapp ? (
				<div>
					{whatsapp ? (
						<a
							href={whatsappHref(whatsapp)}
							target="_blank"
							rel="noopener"
							className="site-btn site-btn-primary"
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
