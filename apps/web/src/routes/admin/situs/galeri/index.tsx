import { createFileRoute, Link } from "@tanstack/react-router";
import { ImageIcon } from "lucide-react";
import {
	ContentListScreen,
	type ContentTab,
} from "@/admin/content/content-list";
import { StatusBadge } from "@/admin/content/status-badge";
import { useDocumentTitle } from "@/admin/document-title";
import { Card } from "@/components/ui/card";
import { STATUS_LABELS } from "@/lib/content-labels";
import { pickVariant } from "@/lib/media";
import { tabSearch } from "@/lib/tab-search";

export const Route = createFileRoute("/admin/situs/galeri/")({
	validateSearch: tabSearch,
	component: AlbumList,
});

const TABS: ContentTab[] = [
	{
		value: "all",
		label: "Semua",
		params: {},
		count: (c) => c.draft + c.submitted + c.published,
	},
	{
		value: "published",
		label: STATUS_LABELS.published,
		params: { status: "published" },
		count: (c) => c.published,
	},
	{
		value: "draft",
		label: STATUS_LABELS.draft,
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

const COVER_WIDTH = 480;

function AlbumList() {
	useDocumentTitle("Galeri");
	return (
		<ContentListScreen
			kind="album"
			title="Galeri"
			description="Album foto. Galeri di situs menampilkan semua album yang terbit."
			newLabel="Buat album"
			newTo="/admin/situs/galeri/baru"
			tabs={TABS}
			columns={[]}
			rowTo={(id) => `/admin/situs/galeri/${id}`}
			card={(item, { to, menu }) => {
				const cover = item.cover
					? pickVariant(item.cover.variants, COVER_WIDTH)
					: undefined;
				return (
					<Card className="gap-0 overflow-hidden py-0">
						{cover ? (
							<img
								src={cover.url}
								alt=""
								loading="lazy"
								className="aspect-4/3 w-full object-cover"
							/>
						) : (
							<div
								aria-hidden="true"
								className="grid aspect-4/3 w-full place-items-center bg-muted text-muted-foreground"
							>
								<ImageIcon className="size-8" />
							</div>
						)}
						<div className="flex flex-col gap-2 p-3">
							<Link to={to} className="truncate font-medium hover:underline">
								{item.title}
							</Link>
							<div className="flex items-center justify-between gap-2">
								<div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
									<span>{item.photo_count ?? 0} foto</span>
									<StatusBadge status={item.status} />
								</div>
								{menu}
							</div>
						</div>
					</Card>
				);
			}}
		/>
	);
}
