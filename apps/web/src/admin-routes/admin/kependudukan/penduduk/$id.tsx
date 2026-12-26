import { createFileRoute } from "@tanstack/react-router";
import { Fragment } from "react";
import { useDocumentTitle } from "@/admin/document-title";
import {
	ResidentActions,
	ResidentName,
	ResidentPage,
	ResidentPrint,
	ResidentSummary,
} from "@/admin/population/resident-page";
import { PopulationScreen } from "@/admin/population/screen";

export const Route = createFileRoute("/admin/kependudukan/penduduk/$id")({
	component: () => {
		// Never whose (D-70).
		useDocumentTitle("Data warga");
		const { id } = Route.useParams();
		return (
			<PopulationScreen
				title={<ResidentName id={id} />}
				description={<ResidentSummary id={id} />}
				permission="resident.read"
				actions={
					<Fragment key={id}>
						<ResidentPrint id={id} />
						<ResidentActions id={id} />
					</Fragment>
				}
			>
				<ResidentPage key={id} id={id} />
			</PopulationScreen>
		);
	},
});
