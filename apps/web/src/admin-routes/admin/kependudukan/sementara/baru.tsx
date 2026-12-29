import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { useDocumentTitle } from "@/admin/document-title";
import { PopulationScreen } from "@/admin/population/screen";
import { emptyStay } from "@/admin/population/stay-draft";
import { StayForm } from "@/admin/population/stay-form";

export const Route = createFileRoute("/admin/kependudukan/sementara/baru")({
	component: () => {
		useDocumentTitle("Catat penduduk sementara");
		return (
			<PopulationScreen
				title="Catat penduduk sementara"
				permission="resident.write"
			>
				<NewStay />
			</PopulationScreen>
		);
	},
});

function NewStay() {
	const navigate = useNavigate();
	const [initial] = useState(emptyStay);
	return (
		<StayForm
			initial={initial}
			onSaved={(id) =>
				void navigate({
					to: "/admin/kependudukan/sementara/$id",
					params: { id },
					// Going back leads to the list, not to an empty form.
					replace: true,
					// What stands in the form is saved.
					ignoreBlocker: true,
				})
			}
		/>
	);
}
