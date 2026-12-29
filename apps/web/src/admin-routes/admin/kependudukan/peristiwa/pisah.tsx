import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { eventSearch } from "@/admin/population/event-search";
import { RegroupForm } from "@/admin/population/regroup-form";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/peristiwa/pisah")({
	validateSearch: eventSearch,
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Pisah atau gabung keluarga");
		const { keluarga, warga } = Route.useSearch();
		return (
			<PopulationScreen
				title="Pisah atau gabung keluarga"
				description="Sebagian anggota membentuk keluarga baru, atau masuk ke keluarga lain di desa ini."
				permission="resident.write"
			>
				<RegroupForm family={keluarga} resident={warga} />
			</PopulationScreen>
		);
	},
});
