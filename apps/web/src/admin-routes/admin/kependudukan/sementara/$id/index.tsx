import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { PopulationScreen } from "@/admin/population/screen";
import { StayActions, StayPage, StayTitle } from "@/admin/population/stay-page";

export const Route = createFileRoute("/admin/kependudukan/sementara/$id/")({
	component: () => {
		// Never whose (D-70).
		useDocumentTitle("Data penduduk sementara");
		const { id } = Route.useParams();
		return (
			<PopulationScreen
				title={<StayTitle id={id} />}
				permission="resident.read"
				actions={<StayActions key={id} id={id} />}
			>
				<StayPage key={id} id={id} />
			</PopulationScreen>
		);
	},
});
