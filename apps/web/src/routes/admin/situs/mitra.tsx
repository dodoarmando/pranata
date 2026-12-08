import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { PartnersScreen } from "@/admin/home-lists/partners-screen";
import { RequirePermission } from "@/admin/require-permission";

export const Route = createFileRoute("/admin/situs/mitra")({
	component: () => {
		useDocumentTitle("Mitra");
		return (
			<RequirePermission permission="content.publish">
				<PartnersScreen />
			</RequirePermission>
		);
	},
});
