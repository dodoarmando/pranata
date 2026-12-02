import { createFileRoute } from "@tanstack/react-router";
import { NewsPostForm } from "@/admin/content/news-post-form";

export const Route = createFileRoute("/admin/situs/berita/baru")({
	head: () => ({ meta: [{ title: "Tulis berita · Admin Pranata" }] }),
	component: () => <NewsPostForm post={null} />,
});
