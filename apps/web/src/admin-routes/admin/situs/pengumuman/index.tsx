import { createFileRoute } from "@tanstack/react-router";
import {
	ContentListScreen,
	type ContentTab,
	statusColumn,
	titleColumn,
} from "@/admin/content/content-list";
import { StatusBadge } from "@/admin/content/status-badge";
import { useDocumentTitle } from "@/admin/document-title";
import { Badge } from "@/components/ui/badge";
import { tabSearch } from "@/lib/tab-search";
import { formatPeriod, periodEffect } from "@/lib/village-time";

export const Route = createFileRoute("/admin/situs/pengumuman/")({
	validateSearch: tabSearch,
	component: AnnouncementList,
});

const EFFECT_LABELS = {
	current: "Berlaku",
	upcoming: "Akan berlaku",
	ended: "Berakhir",
} as const;

// The period decides these tabs, not the status, so the counts by status do
// not describe them.
const TABS: ContentTab[] = [
	{
		value: "all",
		label: "Semua",
		params: {},
		count: (c) => c.draft + c.submitted + c.published,
	},
	{ value: "current", label: "Berlaku", params: { effect: "current" } },
	{ value: "upcoming", label: "Akan berlaku", params: { effect: "upcoming" } },
	{ value: "ended", label: "Berakhir", params: { effect: "ended" } },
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

function AnnouncementList() {
	useDocumentTitle("Pengumuman");
	return (
		<ContentListScreen
			kind="announcement"
			title="Pengumuman"
			description="Tampil di beranda hanya selama masa berlakunya."
			newLabel="Buat pengumuman"
			newTo="/admin/situs/pengumuman/baru"
			tabs={TABS}
			columns={[
				titleColumn(),
				{
					header: "Berlaku",
					labelled: true,
					cell: (item) =>
						item.starts_on && item.ends_on
							? formatPeriod(item.starts_on, item.ends_on)
							: null,
				},
				{
					...statusColumn,
					// A Published one says whether it is shown today.
					cell: (item, helpers) => {
						const effect =
							item.status === "published" && item.starts_on && item.ends_on
								? periodEffect(item.starts_on, item.ends_on, helpers.timeZone)
								: null;
						return effect ? (
							<Badge variant={effect === "current" ? "secondary" : "outline"}>
								{EFFECT_LABELS[effect]}
							</Badge>
						) : (
							<StatusBadge status={item.status} />
						);
					},
				},
			]}
			rowTo={(id) => `/admin/situs/pengumuman/${id}`}
		/>
	);
}
