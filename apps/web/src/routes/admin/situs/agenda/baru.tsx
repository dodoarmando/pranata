import { createFileRoute } from "@tanstack/react-router";
import { EventForm } from "@/admin/content/event-form";
import { useDocumentTitle } from "@/admin/document-title";

export const Route = createFileRoute("/admin/situs/agenda/baru")({
	component: () => {
		useDocumentTitle("Tambah agenda");
		return <EventForm event={null} />;
	},
});
