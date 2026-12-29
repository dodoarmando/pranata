import { useQuery } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { PageError, PageLoading } from "@/admin/page";
import { PopulationScreen } from "@/admin/population/screen";
import { draftFromStay } from "@/admin/population/stay-draft";
import { readStay, StayForm } from "@/admin/population/stay-form";
import { getRevealStayUrl } from "@/api/generated/population/population";

export const Route = createFileRoute("/admin/kependudukan/sementara/$id/ubah")({
	component: () => {
		useDocumentTitle("Ubah penduduk sementara");
		const { id } = Route.useParams();
		return (
			<PopulationScreen
				title="Ubah penduduk sementara"
				permission="resident.write"
			>
				<EditStay key={id} id={id} />
			</PopulationScreen>
		);
	},
});

function EditStay({ id }: Readonly<{ id: string }>) {
	const navigate = useNavigate();
	// Each read leaves an Audit Entry (D-68), so it happens once per visit, and
	// the number does not stay in the cache after it.
	const stay = useQuery({
		queryKey: [getRevealStayUrl(id)],
		queryFn: ({ signal }) => readStay(id, { signal }),
		staleTime: Number.POSITIVE_INFINITY,
		gcTime: 0,
		refetchOnWindowFocus: false,
		refetchOnReconnect: false,
	});
	if (!stay.data) {
		return stay.isError ? (
			<PageError>{errorMessage(stay.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	return (
		<StayForm
			initial={draftFromStay(stay.data)}
			onSaved={() =>
				void navigate({
					to: "/admin/kependudukan/sementara/$id",
					params: { id },
					// What stands in the form is saved.
					ignoreBlocker: true,
				})
			}
		/>
	);
}
