import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { QuickLinksScreen } from "@/admin/home-lists/quick-links-screen";
import { RequirePermission } from "@/admin/require-permission";

export const Route = createFileRoute("/admin/situs/tautan-cepat")({
	component: () => {
		useDocumentTitle("Tautan cepat");
		return (
			<RequirePermission permission="content.publish">
				<QuickLinksScreen />
			</RequirePermission>
		);
	},
});
