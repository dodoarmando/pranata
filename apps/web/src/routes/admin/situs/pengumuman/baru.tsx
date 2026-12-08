import { createFileRoute } from "@tanstack/react-router";
import { AnnouncementForm } from "@/admin/content/announcement-form";
import { useDocumentTitle } from "@/admin/document-title";

export const Route = createFileRoute("/admin/situs/pengumuman/baru")({
	component: () => {
		useDocumentTitle("Buat pengumuman");
		return <AnnouncementForm item={null} />;
	},
});
