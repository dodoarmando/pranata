import { createFileRoute } from "@tanstack/react-router";
import { NewsPostForm } from "@/admin/content/news-post-form";
import { useGetNewsPost } from "@/api/generated/news/news";
import { Skeleton } from "@/components/ui/skeleton";
import { messageFor } from "@/lib/errors";

export const Route = createFileRoute("/admin/situs/berita/$id")({
	head: () => ({ meta: [{ title: "Ubah berita · Admin Pranata" }] }),
	component: EditNews,
});

function EditNews() {
	const { id } = Route.useParams();
	const post = useGetNewsPost(id);
	if (post.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(post.error.messageCode)}
			</p>
		);
	}
	if (!post.data) {
		return (
			<div className="mx-auto flex max-w-5xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}
	// Keyed by id so moving between posts never carries one's edits to another.
	return <NewsPostForm key={post.data.id} post={post.data} />;
}
