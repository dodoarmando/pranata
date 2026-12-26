import { createFileRoute } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { PeopleList, PeoplePrint } from "@/admin/population/people-list";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/penduduk/")({
	component: () => {
		useDocumentTitle("Penduduk");
		return (
			<PopulationScreen
				title="Penduduk"
				permission="resident.read"
				actions={<PeoplePrint />}
			>
				<PeopleList />
			</PopulationScreen>
		);
	},
});
