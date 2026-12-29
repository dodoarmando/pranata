import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { DeathForm } from "@/admin/population/death-form";
import { eventSearch } from "@/admin/population/event-search";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/peristiwa/kematian")({
	validateSearch: eventSearch,
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Catat kematian");
		const { keluarga, warga } = Route.useSearch();
		return (
			<PopulationScreen title="Catat kematian" permission="resident.write">
				<DeathForm family={keluarga} resident={warga} />
			</PopulationScreen>
		);
	},
});
