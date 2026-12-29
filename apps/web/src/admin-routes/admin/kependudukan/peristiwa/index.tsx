import { createFileRoute, Link } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { onlyAfterLock } from "@/admin/population/baseline-guard";
import { EventList } from "@/admin/population/event-list";
import { RecordMenu } from "@/admin/population/record-menu";
import { PopulationScreen } from "@/admin/population/screen";
import { useCanRecord } from "@/admin/population/use-can-change";

export const Route = createFileRoute("/admin/kependudukan/peristiwa/")({
	beforeLoad: onlyAfterLock,
	component: () => {
		useDocumentTitle("Peristiwa");
		return (
			<PopulationScreen
				title="Peristiwa"
				description={<Description />}
				permission="resident.read"
				actions={
					<RecordMenu
						forms={["birth", "death", "arrival", "departure", "regroup"]}
					/>
				}
			>
				<EventList />
			</PopulationScreen>
		);
	},
});

function Description() {
	const canRecord = useCanRecord();
	return (
		<>
			Kelahiran, kematian, kedatangan, kepindahan, dan perpindahan di dalam desa
			sejak data awal dikunci.
			{canRecord ? (
				<>
					{" "}
					Pindah RT dicatat dari{" "}
					<Link
						to="/admin/kependudukan/keluarga"
						className="font-medium underline underline-offset-4"
					>
						daftar keluarga
					</Link>
					.
				</>
			) : null}
		</>
	);
}
