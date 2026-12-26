import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { FamilyList } from "@/admin/population/family-list";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/keluarga/")({
	component: () => {
		useDocumentTitle("Keluarga");
		return (
			<PopulationScreen title="Keluarga" permission="resident.read">
				<FamilyList />
			</PopulationScreen>
		);
	},
});
