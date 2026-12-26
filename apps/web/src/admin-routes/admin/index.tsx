import { createFileRoute } from "@tanstack/react-router";
import { DashboardScreen } from "@/admin/dashboard";
import { useDocumentTitle } from "@/admin/document-title";

export const Route = createFileRoute("/admin/")({
	component: Home,
});

function Home() {
	useDocumentTitle("Beranda");
	const { session } = Route.useRouteContext();
	return (
		<DashboardScreen user={session.user} residentData={session.resident_data} />
	);
}
