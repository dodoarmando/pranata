import { createFileRoute } from "@tanstack/react-router";
import {
	ContentListScreen,
	type ContentTab,
	titleColumn,
} from "@/admin/content/content-list";
import { StatusBadge } from "@/admin/content/status-badge";
import { useEventCancel } from "@/admin/content/use-event-cancel";
import { useDocumentTitle } from "@/admin/document-title";
import { Badge } from "@/components/ui/badge";
import { tabSearch } from "@/lib/tab-search";
import { formatEventTime } from "@/lib/village-time";

export const Route = createFileRoute("/admin/situs/agenda/")({
	validateSearch: tabSearch,
	component: EventList,
});

// Upcoming and past split by time, not status, so the counts by status do not
// describe them.
const TABS: ContentTab[] = [
	{ value: "upcoming", label: "Akan datang", params: { when: "upcoming" } },
	{ value: "past", label: "Telah lewat", params: { when: "past" } },
	{
		value: "draft",
		label: "Draf",
		params: { status: "draft" },
		count: (c) => c.draft,
	},
	{
		value: "submitted",
		label: "Diajukan",
		params: { status: "submitted" },
		count: (c) => c.submitted,
	},
];

function EventList() {
	useDocumentTitle("Agenda");
	const cancellation = useEventCancel();
	return (
		<ContentListScreen
			kind="event"
			title="Agenda"
			description="Kegiatan desa terjadwal dengan waktu mulai, selesai, dan lokasi."
			newLabel="Tambah agenda"
			newTo="/admin/situs/agenda/baru"
			tabs={TABS}
			extras={cancellation}
			columns={[
				titleColumn((item) => item.location ?? ""),
				{
					header: "Waktu",
					cell: (item, { timeZone }) =>
						item.starts_at && item.ends_at
							? formatEventTime(item.starts_at, item.ends_at, timeZone)
							: null,
				},
				{
					header: "Status",
					cell: (item) => (
						<div className="flex flex-wrap gap-1">
							<StatusBadge status={item.status} />
							{item.cancelled ? (
								<Badge variant="destructive">Dibatalkan</Badge>
							) : null}
						</div>
					),
				},
			]}
			rowTo={(id) => `/admin/situs/agenda/${id}`}
		/>
	);
}
