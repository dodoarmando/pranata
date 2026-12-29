import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { ChangePage, ChangeTitle } from "@/admin/population/change-page";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/peristiwa/$id")({
	beforeLoad: onlyAfterLock,
	component: () => {
		// Never whose (D-70).
		useDocumentTitle("Catatan peristiwa");
		const { id } = Route.useParams();
		return (
			<PopulationScreen
				title={<ChangeTitle id={id} />}
				permission="resident.read"
			>
				<ChangePage key={id} id={id} />
			</PopulationScreen>
		);
	},
});
