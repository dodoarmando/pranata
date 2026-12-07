import { createFileRoute } from "@tanstack/react-router";
import { RequirePermission } from "@/admin/require-permission";
import { WelcomeScreen } from "@/admin/website/welcome-screen";

export const Route = createFileRoute("/admin/situs/sambutan")({
	head: () => ({ meta: [{ title: "Sambutan Kepala Desa · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="content.publish">
			<WelcomeScreen />
		</RequirePermission>
	),
});
