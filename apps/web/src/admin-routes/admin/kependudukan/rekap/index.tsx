import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { MonthsPage } from "@/admin/population/months-list";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/rekap/")({
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Rekap bulanan");
		return (
			<PopulationScreen
				title="Rekap bulanan"
				description="Satu baris untuk setiap bulan sejak data awal dikunci."
				permission="resident.read"
			>
				<MonthsPage />
			</PopulationScreen>
		);
	},
});
