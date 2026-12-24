import { createFileRoute } from "@tanstack/react-router";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { NewsPostForm } from "@/admin/content/news-post-form";
import { useDocumentTitle } from "@/admin/document-title";
import { useGetNewsPost } from "@/api/generated/news/news";

export const Route = createFileRoute("/admin/situs/berita/$id")({
	component: EditNews,
});

function EditNews() {
	useDocumentTitle("Ubah berita");
	const { id } = Route.useParams();
	const post = useGetNewsPost(id, FRESH_DETAIL);
	// Keyed by id so moving between posts never carries one's edits to another.
	return (
		<ContentDetail title="Ubah berita" query={post}>
			{(item) => <NewsPostForm key={item.id} post={item} />}
		</ContentDetail>
	);
}
