import { createFileRoute } from "@tanstack/react-router";
import { AnnouncementForm } from "@/admin/content/announcement-form";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { useDocumentTitle } from "@/admin/document-title";
import { useGetAnnouncement } from "@/api/generated/announcements/announcements";

export const Route = createFileRoute("/admin/situs/pengumuman/$id")({
	component: EditAnnouncement,
});

function EditAnnouncement() {
	useDocumentTitle("Ubah pengumuman");
	const { id } = Route.useParams();
	const announcement = useGetAnnouncement(id, FRESH_DETAIL);
	// Keyed by id so moving between items never carries one's edits to another.
	return (
		<ContentDetail title="Ubah pengumuman" query={announcement}>
			{(item) => <AnnouncementForm key={item.id} item={item} />}
		</ContentDetail>
	);
}
