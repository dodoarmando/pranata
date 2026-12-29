import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { BirthForm } from "@/admin/population/birth-form";
import { eventSearch } from "@/admin/population/event-search";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/peristiwa/kelahiran")(
	{
		validateSearch: eventSearch,
		beforeLoad: onlyAfterLock,
		component: () => {
			useDocumentTitle("Catat kelahiran");
			const { keluarga } = Route.useSearch();
			return (
				<PopulationScreen title="Catat kelahiran" permission="resident.write">
					<BirthForm family={keluarga} />
				</PopulationScreen>
			);
		},
	},
);
