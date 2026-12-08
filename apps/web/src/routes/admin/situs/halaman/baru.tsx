import { createFileRoute } from "@tanstack/react-router";
import { PageForm } from "@/admin/content/page-form";
import { useDocumentTitle } from "@/admin/document-title";

export const Route = createFileRoute("/admin/situs/halaman/baru")({
	component: () => {
		useDocumentTitle("Buat halaman");
		return <PageForm item={null} />;
	},
});
