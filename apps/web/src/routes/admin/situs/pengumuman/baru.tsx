import { createFileRoute } from "@tanstack/react-router";
import { AnnouncementForm } from "@/admin/content/announcement-form";

export const Route = createFileRoute("/admin/situs/pengumuman/baru")({
	head: () => ({ meta: [{ title: "Buat pengumuman · Admin Pranata" }] }),
	component: () => <AnnouncementForm item={null} />,
});
