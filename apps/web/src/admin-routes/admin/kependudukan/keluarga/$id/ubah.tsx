import { useQuery } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { PageError, PageLoading } from "@/admin/page";
import { draftFromInput } from "@/admin/population/family-draft";
import { FamilyForm } from "@/admin/population/family-form";
import { PopulationScreen } from "@/admin/population/screen";
import {
	getFamily,
	getRevealFamilyUrl,
	revealFamily,
} from "@/api/generated/population/population";

export const Route = createFileRoute("/admin/kependudukan/keluarga/$id/ubah")({
	component: EditFamilyScreen,
});

function EditFamilyScreen() {
	useDocumentTitle("Ubah keluarga");
	const { id } = Route.useParams();
	return (
		<PopulationScreen title="Ubah keluarga" permission="resident.write">
			<EditFamily key={id} id={id} />
		</PopulationScreen>
	);
}

function EditFamily({ id }: Readonly<{ id: string }>) {
	const navigate = useNavigate();
	// Each read leaves an Audit Entry (D-68), so it happens once per visit, and
	// the numbers do not stay in the cache after it.
	const family = useQuery({
		queryKey: [getRevealFamilyUrl(id)],
		queryFn: async ({ signal }) => {
			const { place } = await getFamily(id, { signal });
			return { place, input: await revealFamily(id, { signal }) };
		},
		staleTime: Number.POSITIVE_INFINITY,
		gcTime: 0,
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	});
	if (!family.data) {
		return family.isError ? (
			<PageError>{errorMessage(family.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	const { place, input } = family.data;
	return (
		<FamilyForm
			rt={place}
			initial={draftFromInput(input)}
			familyId={id}
			onSaved={({ rt_id: rtId }) => {
				toast.success("Keluarga tersimpan.");
				void navigate({
					to: "/admin/kependudukan/data-awal/rt/$rtId",
					params: { rtId },
					// What stands in the form is saved.
					ignoreBlocker: true,
				});
			}}
		/>
	);
}
