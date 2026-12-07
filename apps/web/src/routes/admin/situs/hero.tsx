import { createFileRoute } from "@tanstack/react-router";
import { RequirePermission } from "@/admin/require-permission";
import { HeroScreen } from "@/admin/website/hero-screen";

export const Route = createFileRoute("/admin/situs/hero")({
	head: () => ({ meta: [{ title: "Hero beranda · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="content.publish">
			<HeroScreen />
		</RequirePermission>
	),
});
