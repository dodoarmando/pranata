import type { PublicEventSummary } from "@/api/public/model";
import { EventRow } from "@/components/site/event-row";
import { HomeSection } from "./section";

type UpcomingEventsProps = { items: PublicEventSummary[]; zone: string };

// The next Events; a cancelled one stays, labelled (D-26).
export function UpcomingEvents({ items, zone }: UpcomingEventsProps) {
	if (!items.length) return null;
	return (
		<HomeSection
			id="agenda-judul"
			title="Agenda mendatang"
			more={["/agenda", "Semua agenda"]}
			className="is-marble"
		>
			<ul className="site-list">
				{items.map((event) => (
					<li key={event.slug}>
						<EventRow event={event} zone={zone} level={3} />
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
