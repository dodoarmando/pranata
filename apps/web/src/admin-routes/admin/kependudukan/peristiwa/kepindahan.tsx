import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { DepartureForm } from "@/admin/population/departure-form";
import { eventSearch } from "@/admin/population/event-search";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute(
	"/admin/kependudukan/peristiwa/kepindahan",
)({
	validateSearch: eventSearch,
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Catat kepindahan");
		const { keluarga, warga } = Route.useSearch();
		return (
			<PopulationScreen title="Catat kepindahan" permission="resident.write">
				<DepartureForm family={keluarga} resident={warga} />
			</PopulationScreen>
		);
	},
});
