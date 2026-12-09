import type { PublicEventSummary } from "@/api/public/model";
import { IconCalendar } from "@/components/site/icons/calendar";
import { IconPin } from "@/components/site/icons/pin";
import { clock, longDate } from "@/lib/site/format";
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
		>
			<ul className="home-events">
				{items.map((event) => (
					<li key={event.slug}>
						<a
							href={`/agenda/${event.slug}`}
							className={`home-card${event.cancelled ? " is-cancelled" : ""}`}
						>
							{event.cancelled ? (
								<span className="home-badge">Dibatalkan</span>
							) : null}
							<h3>{event.title}</h3>
							<p>
								<IconCalendar />
								<time dateTime={event.starts_at}>
									{longDate(event.starts_at, zone)},{" "}
									{clock(event.starts_at, zone)}
								</time>
							</p>
							<p>
								<IconPin />
								{event.location}
							</p>
						</a>
					</li>
				))}
			</ul>
		</HomeSection>
	);
}
