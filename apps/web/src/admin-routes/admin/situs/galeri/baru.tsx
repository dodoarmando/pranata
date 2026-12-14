import { createFileRoute } from "@tanstack/react-router";
import { AlbumForm } from "@/admin/content/album-form";
import { useDocumentTitle } from "@/admin/document-title";

export const Route = createFileRoute("/admin/situs/galeri/baru")({
	component: () => {
		useDocumentTitle("Buat album");
		return <AlbumForm item={null} />;
	},
});
