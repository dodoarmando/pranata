import { createFileRoute } from "@tanstack/react-router";
import { PageForm } from "@/admin/content/page-form";

export const Route = createFileRoute("/admin/situs/halaman/baru")({
	head: () => ({ meta: [{ title: "Buat halaman · Admin Pranata" }] }),
	component: () => <PageForm item={null} />,
});
