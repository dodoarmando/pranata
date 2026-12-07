import { createFileRoute } from "@tanstack/react-router";
import { QuickLinksScreen } from "@/admin/home-lists/quick-links-screen";
import { RequirePermission } from "@/admin/require-permission";

export const Route = createFileRoute("/admin/situs/tautan-cepat")({
	head: () => ({ meta: [{ title: "Tautan cepat · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="content.publish">
			<QuickLinksScreen />
		</RequirePermission>
	),
});
