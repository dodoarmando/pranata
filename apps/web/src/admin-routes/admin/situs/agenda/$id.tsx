import { createFileRoute } from "@tanstack/react-router";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { EventForm } from "@/admin/content/event-form";
import { useDocumentTitle } from "@/admin/document-title";
import { useGetEvent } from "@/api/generated/events/events";

export const Route = createFileRoute("/admin/situs/agenda/$id")({
	component: EditEvent,
});

function EditEvent() {
	useDocumentTitle("Ubah agenda");
	const { id } = Route.useParams();
	const event = useGetEvent(id, FRESH_DETAIL);
	// Keyed by id so moving between items never carries one's edits to another.
	return (
		<ContentDetail title="Ubah agenda" query={event}>
			{(item) => <EventForm key={item.id} event={item} />}
		</ContentDetail>
	);
}
