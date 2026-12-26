import { createFileRoute, Link } from "@tanstack/react-router";
import { useState } from "react";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { PageError, PageLoading } from "@/admin/page";
import { emptyDraft } from "@/admin/population/family-draft";
import { FamilyForm } from "@/admin/population/family-form";
import { RtTyped, useRt } from "@/admin/population/place-picker";
import { PopulationScreen } from "@/admin/population/screen";
import { ButtonLink } from "@/components/ui/button";
import { messageFor } from "@/lib/errors";

export const Route = createFileRoute(
	"/admin/kependudukan/data-awal/rt/$rtId/baru",
)({ component: NewFamilyScreen });

function NewFamilyScreen() {
	useDocumentTitle("Tambah keluarga");
	const { rtId } = Route.useParams();
	return (
		<PopulationScreen
			title="Tambah keluarga"
			description={<RtTyped rtId={rtId} />}
			permission="resident.write"
			wide
			actions={
				<ButtonLink
					variant="outline"
					render={
						<Link
							to="/admin/kependudukan/data-awal/rt/$rtId"
							params={{ rtId }}
						/>
					}
				>
					Lihat daftar keluarga
				</ButtonLink>
			}
		>
			<NewFamily key={rtId} rtId={rtId} />
		</PopulationScreen>
	);
}

function NewFamily({ rtId }: Readonly<{ rtId: string }>) {
	const { rt, query } = useRt(rtId);
	// A saved Family makes room for the next one of the same RT.
	const [draft, setDraft] = useState(() => emptyDraft(rtId));
	// The RT as it was found first: the counts are read again after each save,
	// and an RT closed meanwhile must not take the open form with it.
	const [place, setPlace] = useState(rt?.place);
	if (!place && rt) setPlace(rt.place);
	if (!place && !query.data) {
		return query.isError ? (
			<PageError>{errorMessage(query.error)}</PageError>
		) : (
			<PageLoading />
		);
	}
	if (!place) return <PageError>{messageFor("rt_unknown")}</PageError>;
	return (
		<FamilyForm
			key={draft.id}
			rt={place}
			initial={draft}
			familyId={null}
			onSaved={() => setDraft(emptyDraft(rtId))}
		/>
	);
}
