import type { PublicEventSummary } from "@/api/public/model";
import { IconClock } from "@/components/site/icons/clock";
import { IconPin } from "@/components/site/icons/pin";
import { clock, dayBlock, weekday } from "@/lib/site/format";

type EventRowProps = {
	event: PublicEventSummary;
	zone: string;
	// The heading level under the page's own outline.
	level: 2 | 3;
};

// One Event as one link: its date as on a calendar, then what, when and
// where. A cancelled one stays, labelled (D-26). The home page and the events
// page show the same row.
export function EventRow({ event, zone, level }: EventRowProps) {
	const Heading = level === 2 ? "h2" : "h3";
	const date = dayBlock(event.starts_at, zone);
	return (
		<a
			href={`/agenda/${event.slug}`}
			className={event.cancelled ? "site-event is-cancelled" : "site-event"}
		>
			<time className="site-cal" dateTime={event.starts_at}>
				<b>{date.day}</b>
				<span>{date.month}</span>
			</time>
			<div>
				<Heading>{event.title}</Heading>
				<p className="site-metas">
					<span>
						<IconClock />
						{weekday(event.starts_at, zone)}, {clock(event.starts_at, zone)}
					</span>
					<span>
						<IconPin />
						{event.location}
					</span>
				</p>
			</div>
			<p className="site-tags">
				{event.cancelled ? (
					<span className="site-badge">Dibatalkan</span>
				) : null}
				<span className="site-tag">{event.category.name}</span>
			</p>
		</a>
	);
}
