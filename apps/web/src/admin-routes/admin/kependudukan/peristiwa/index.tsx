import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { EventList } from "@/admin/population/event-list";
import { RecordMenu } from "@/admin/population/record-menu";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/peristiwa/")({
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Peristiwa");
		return (
			<PopulationScreen
				title="Peristiwa"
				description="Kelahiran, kematian, kedatangan, kepindahan, dan perpindahan di dalam desa sejak data awal dikunci."
				permission="resident.read"
				actions={
					<RecordMenu forms={["birth", "death", "arrival", "departure"]} />
				}
			>
				<EventList />
			</PopulationScreen>
		);
	},
});
