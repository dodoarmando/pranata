import { createFileRoute } from "@tanstack/react-router";
import { EventForm } from "@/admin/content/event-form";

export const Route = createFileRoute("/admin/situs/agenda/baru")({
	head: () => ({ meta: [{ title: "Tambah agenda · Admin Pranata" }] }),
	component: () => <EventForm event={null} />,
});
