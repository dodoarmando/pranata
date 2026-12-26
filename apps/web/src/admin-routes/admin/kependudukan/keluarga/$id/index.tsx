import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import {
	FamilyActions,
	FamilyPage,
	FamilyTitle,
} from "@/admin/population/family-page";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/keluarga/$id/")({
	component: () => {
		// Never whose (D-70).
		useDocumentTitle("Data keluarga");
		const { id } = Route.useParams();
		return (
			<PopulationScreen
				title={<FamilyTitle id={id} />}
				permission="resident.read"
				actions={<FamilyActions key={id} id={id} />}
			>
				<FamilyPage key={id} id={id} />
			</PopulationScreen>
		);
	},
});
