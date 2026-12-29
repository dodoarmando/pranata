import { createFileRoute, Link, useRouteContext } from "@tanstack/react-router";
import { PlusIcon } from "lucide-react";
import { useDocumentTitle } from "@/admin/document-title";
import { PopulationScreen } from "@/admin/population/screen";
import { StayList } from "@/admin/population/stay-list";
import { ButtonLink } from "@/components/ui/button";
import { can } from "@/lib/permissions";

export const Route = createFileRoute("/admin/kependudukan/sementara/")({
	component: () => {
		useDocumentTitle("Penduduk sementara");
		const { session } = useRouteContext({ from: "/admin" });
		return (
			<PopulationScreen
				title="Penduduk sementara"
				description="Orang yang tinggal sementara di desa, misalnya tamu atau pekerja. Mereka tidak dihitung sebagai penduduk."
				permission="resident.read"
				actions={
					can(session, "resident.write") ? (
						<ButtonLink
							render={<Link to="/admin/kependudukan/sementara/baru" />}
						>
							<PlusIcon data-icon="inline-start" />
							Catat kedatangan
						</ButtonLink>
					) : null
				}
			>
				<StayList />
			</PopulationScreen>
		);
	},
});
