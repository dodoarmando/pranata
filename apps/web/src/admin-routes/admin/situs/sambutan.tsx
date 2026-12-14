import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { RequirePermission } from "@/admin/require-permission";
import { WelcomeScreen } from "@/admin/website/welcome-screen";

export const Route = createFileRoute("/admin/situs/sambutan")({
	component: () => {
		useDocumentTitle("Sambutan Kepala Desa");
		return (
			<RequirePermission permission="content.publish">
				<WelcomeScreen />
			</RequirePermission>
		);
	},
});
