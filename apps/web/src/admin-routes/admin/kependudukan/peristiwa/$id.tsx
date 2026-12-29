import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { ChangePage, ChangeTitle } from "@/admin/population/change-page";
import { PopulationScreen } from "@/admin/population/screen";
import { VoidAction } from "@/admin/population/void-dialog";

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
				actions={<VoidAction key={id} id={id} />}
			>
				<ChangePage key={id} id={id} />
			</PopulationScreen>
		);
	},
});
