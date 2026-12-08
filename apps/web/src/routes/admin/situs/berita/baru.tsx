import { createFileRoute } from "@tanstack/react-router";
import { NewsPostForm } from "@/admin/content/news-post-form";
import { useDocumentTitle } from "@/admin/document-title";

export const Route = createFileRoute("/admin/situs/berita/baru")({
	component: () => {
		useDocumentTitle("Tulis berita");
		return <NewsPostForm post={null} />;
	},
});
