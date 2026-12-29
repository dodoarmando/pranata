import { useQuery } from "@tanstack/react-query";
import {
	createFileRoute,
	useNavigate,
	useRouteContext,
} from "@tanstack/react-router";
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
		<PopulationScreen title="Ubah keluarga" permission="resident.write" wide>
			<EditFamily key={id} id={id} />
		</PopulationScreen>
	);
}

function EditFamily({ id }: Readonly<{ id: string }>) {
	const navigate = useNavigate();
	const { session } = useRouteContext({ from: "/admin" });
	// Each read leaves an Audit Entry (D-68), so it happens once per visit, and
	// the numbers do not stay in the cache after it.
	const family = useQuery({
		queryKey: [getRevealFamilyUrl(id)],
		queryFn: async ({ signal }) => {
			const { place, members } = await getFamily(id, { signal });
			const states = Object.fromEntries(
				members.map((member) => [member.id, member.state]),
			);
			return { place, states, input: await revealFamily(id, { signal }) };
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
	const { place, states, input } = family.data;
	return (
		<FamilyForm
			rt={place}
			locked={session.population_locked ? states : undefined}
			initial={draftFromInput(input)}
			familyId={id}
			onSaved={() =>
				void navigate({
					to: "/admin/kependudukan/keluarga/$id",
					params: { id },
					// What stands in the form is saved.
					ignoreBlocker: true,
				})
			}
		/>
	);
}
