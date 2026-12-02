import { createFileRoute } from "@tanstack/react-router";
import { AlbumForm } from "@/admin/content/album-form";

export const Route = createFileRoute("/admin/situs/galeri/baru")({
	head: () => ({ meta: [{ title: "Buat album · Admin Pranata" }] }),
	component: () => <AlbumForm item={null} />,
});
