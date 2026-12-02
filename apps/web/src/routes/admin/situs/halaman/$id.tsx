import { createFileRoute } from "@tanstack/react-router";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { PageForm } from "@/admin/content/page-form";
import { useGetPage } from "@/api/generated/pages/pages";

export const Route = createFileRoute("/admin/situs/halaman/$id")({
	head: () => ({ meta: [{ title: "Ubah halaman · Admin Pranata" }] }),
	component: EditPage,
});

function EditPage() {
	const { id } = Route.useParams();
	const page = useGetPage(id, FRESH_DETAIL);
	// Keyed by id so moving between items never carries one's edits to another.
	return (
		<ContentDetail query={page}>
			{(item) => <PageForm key={item.id} item={item} />}
		</ContentDetail>
	);
}
