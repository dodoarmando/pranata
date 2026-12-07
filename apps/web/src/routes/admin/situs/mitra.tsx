import { createFileRoute } from "@tanstack/react-router";
import { PartnersScreen } from "@/admin/home-lists/partners-screen";
import { RequirePermission } from "@/admin/require-permission";

export const Route = createFileRoute("/admin/situs/mitra")({
	head: () => ({ meta: [{ title: "Mitra · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="content.publish">
			<PartnersScreen />
		</RequirePermission>
	),
});
