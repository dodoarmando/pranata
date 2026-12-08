import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { RequirePermission } from "@/admin/require-permission";
import { HeroScreen } from "@/admin/website/hero-screen";

export const Route = createFileRoute("/admin/situs/hero")({
	component: () => {
		useDocumentTitle("Hero beranda");
		return (
			<RequirePermission permission="content.publish">
				<HeroScreen />
			</RequirePermission>
		);
	},
});
