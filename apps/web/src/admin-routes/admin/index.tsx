import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { AdminHome } from "@/admin/layout";

export const Route = createFileRoute("/admin/")({
	component: Home,
});

function Home() {
	useDocumentTitle("Beranda");
	const { session } = Route.useRouteContext();
	return <AdminHome name={session.user.display_name} />;
}
