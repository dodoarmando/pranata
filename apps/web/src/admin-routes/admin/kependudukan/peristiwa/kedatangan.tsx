import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { ArrivalForm } from "@/admin/population/arrival-form";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { eventSearch } from "@/admin/population/event-search";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute(
	"/admin/kependudukan/peristiwa/kedatangan",
)({
	validateSearch: eventSearch,
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Catat kedatangan");
		const { keluarga } = Route.useSearch();
		return (
			<PopulationScreen
				title="Catat kedatangan"
				permission="resident.write"
				wide
			>
				<ArrivalForm family={keluarga} />
			</PopulationScreen>
		);
	},
});
