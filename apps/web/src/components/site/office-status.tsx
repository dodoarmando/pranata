import { useEffect, useState } from "react";
import type { VillageProfile } from "@/api/public/model";
import { type OfficeStatus, officeStatus } from "@/lib/office-status";

// Whether the office is open at this minute. Told by the visitor's browser
// once the page has loaded: the HTML is cached (D-12), so the server cannot
// know. The line keeps its height until then.
export function OfficeStatusLine({
	village,
}: Readonly<{ village: VillageProfile }>) {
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
	return (
		<p className="site-status" data-open={status?.open}>
			{status ? (
				<>
					<i aria-hidden="true" />
					<span>
						<strong>{status.open ? "Buka" : "Tutup"}</strong>, {status.next}
					</span>
				</>
			) : null}
		</p>
	);
}
