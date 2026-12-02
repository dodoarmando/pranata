import { createFileRoute } from "@tanstack/react-router";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { NewsPostForm } from "@/admin/content/news-post-form";
import { useGetNewsPost } from "@/api/generated/news/news";

export const Route = createFileRoute("/admin/situs/berita/$id")({
	head: () => ({ meta: [{ title: "Ubah berita · Admin Pranata" }] }),
	component: EditNews,
});

function EditNews() {
	const { id } = Route.useParams();
	const post = useGetNewsPost(id, FRESH_DETAIL);
	// Keyed by id so moving between posts never carries one's edits to another.
	return (
		<ContentDetail query={post}>
			{(item) => <NewsPostForm key={item.id} post={item} />}
		</ContentDetail>
	);
}
