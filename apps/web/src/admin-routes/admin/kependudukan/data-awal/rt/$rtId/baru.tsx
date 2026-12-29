import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { PageError, PageLoading } from "@/admin/page";
import { onlyBeforeLock } from "@/admin/population/baseline-guard";
import { emptyDraft, type FormDraft } from "@/admin/population/family-draft";
import { FamilyForm } from "@/admin/population/family-form";
import { FileProblems } from "@/admin/population/file-problems";
import {
	familySaved,
	importState,
	markOpened,
	openRefused,
	refusedFamily,
} from "@/admin/population/import-store";
import { RtTyped, useRt } from "@/admin/population/place-picker";
import { PopulationScreen } from "@/admin/population/screen";
import type { SavedFamily } from "@/admin/population/use-family-save";
import type { Place } from "@/api/generated/model";
import { ButtonLink } from "@/components/ui/button";
import { messageFor } from "@/lib/errors";

export const Route = createFileRoute(
	"/admin/kependudukan/data-awal/rt/$rtId/baru",
)({
	// The Family's first row in the file that is being taken over, when it could
	// not be. The row and nothing else: an address may not name anybody (D-70).
	validateSearch: (search: Record<string, unknown>): { baris?: number } => {
		const row = Number(search.baris);
		return Number.isInteger(row) && row > 0 ? { baris: row } : {};
	},
	beforeLoad: onlyBeforeLock,
	component: NewFamilyScreen,
});

function NewFamilyScreen() {
	const { rtId } = Route.useParams();
	const { baris: row } = Route.useSearch();
	useDocumentTitle(row ? "Lengkapi keluarga" : "Tambah keluarga");
	return (
		<PopulationScreen
			title={row ? "Lengkapi keluarga" : "Tambah keluarga"}
			description={<RtTyped rtId={rtId} />}
			permission="resident.write"
			wide
			actions={
				<>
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
					{row ? <BackToImport /> : null}
				</>
			}
		>
			{row ? (
				<RefusedFamilyForm key={`${rtId} ${row}`} rtId={rtId} row={row} />
			) : (
				<NewFamily key={rtId} rtId={rtId} />
			)}
		</PopulationScreen>
	);
}

function BackToImport() {
	return (
		<ButtonLink
			variant="outline"
			// The list goes to the Family that was opened.
			render={
				<Link to="/admin/kependudukan/data-awal/impor" resetScroll={false} />
			}
		>
			Kembali ke hasil impor
		</ButtonLink>
	);
}

function NewFamily({ rtId }: Readonly<{ rtId: string }>) {
	// A saved Family makes room for the next one of the same RT.
	const [draft, setDraft] = useState(() => emptyDraft(rtId));
	return (
		<FormInRt
			rtId={rtId}
			initial={draft}
			onSaved={() => setDraft(emptyDraft(rtId))}
		/>
	);
}

// A Family that an import could not take over, filled with what the file holds.
function RefusedFamilyForm({
	rtId,
	row,
}: Readonly<{ rtId: string; row: number }>) {
	const navigate = useNavigate();
	const [{ family, draft, saved }] = useState(() => {
		const draft = openRefused(row);
		return {
			family: refusedFamily(row),
			// The User may have chosen another RT than the file's.
			draft: draft && { ...draft, rt_id: rtId },
			saved: importState().saved.has(row),
		};
	});
	useEffect(() => markOpened(row), [row]);
	if (saved) {
		return <p className="text-sm/relaxed">Keluarga ini sudah tersimpan.</p>;
	}
	if (!family || !draft) {
		return (
			<p className="text-sm/relaxed">
				Keluarga ini tidak ada di hasil impor yang sedang terbuka. Kembali ke
				hasil impor, dan pilih lagi berkasnya kalau diminta. Keluarga yang sudah
				tersimpan tidak akan tercatat dua kali.
			</p>
		);
	}
	return (
		<>
			<FileProblems family={family} />
			<FormInRt
				rtId={rtId}
				initial={draft}
				unread
				onSaved={() => {
					familySaved(row);
					void navigate({
						to: "/admin/kependudukan/data-awal/impor",
						resetScroll: false,
						// What stands in the form is saved.
						ignoreBlocker: true,
					});
				}}
			/>
		</>
	);
}

function FormInRt({
	rtId,
	...form
}: Readonly<{
	rtId: string;
	initial: FormDraft;
	unread?: boolean;
	onSaved: (saved: SavedFamily) => void;
}>) {
	const { rt, query } = useRt(rtId);
	// The RT as it was found first: the counts are read again after each save,
	// and an RT closed meanwhile must not take the open form with it.
	const [place, setPlace] = useState<Place | undefined>(rt?.place);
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
		<FamilyForm key={form.initial.id} rt={place} familyId={null} {...form} />
	);
}
