import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import {
	ResidentActions,
	ResidentName,
	ResidentPage,
	ResidentSummary,
} from "@/admin/population/resident-page";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/penduduk/$id")({
	component: () => {
		// Never whose (D-70).
		useDocumentTitle("Data warga");
		const { id } = Route.useParams();
		return (
			<PopulationScreen
				title={<ResidentName id={id} />}
				description={<ResidentSummary id={id} />}
				permission="resident.read"
				actions={<ResidentActions key={id} id={id} />}
			>
				<ResidentPage key={id} id={id} />
			</PopulationScreen>
		);
	},
});
