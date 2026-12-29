import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyBeforeLock } from "@/admin/population/baseline-guard";
import { ImportSteps } from "@/admin/population/import-screen";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/data-awal/impor")({
	beforeLoad: onlyBeforeLock,
	component: ImportScreen,
});

function ImportScreen() {
	useDocumentTitle("Impor dari berkas");
	return (
		<PopulationScreen
			title="Impor dari berkas"
			description="Ambil data penduduk dari berkas Excel. Berkas diperiksa dulu, dan belum ada yang tercatat sebelum Anda menekan Ambil."
			permission="resident.write"
		>
			<ImportSteps />
		</PopulationScreen>
	);
}
