import { createFileRoute } from "@tanstack/react-router";
import { AnnouncementForm } from "@/admin/content/announcement-form";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { useGetAnnouncement } from "@/api/generated/announcements/announcements";

export const Route = createFileRoute("/admin/situs/pengumuman/$id")({
	head: () => ({ meta: [{ title: "Ubah pengumuman · Admin Pranata" }] }),
	component: EditAnnouncement,
});

function EditAnnouncement() {
	const { id } = Route.useParams();
	const announcement = useGetAnnouncement(id, FRESH_DETAIL);
	// Keyed by id so moving between items never carries one's edits to another.
	return (
		<ContentDetail query={announcement}>
			{(item) => <AnnouncementForm key={item.id} item={item} />}
		</ContentDetail>
	);
}
