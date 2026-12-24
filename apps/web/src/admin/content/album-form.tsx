import { useNavigate } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import { AlbumPhotos } from "@/admin/content/album-photos";
import { EditorColumns, EditorPage } from "@/admin/content/editor-page";
import { PublicationBar } from "@/admin/content/publication-bar";
import { summaryOf } from "@/admin/content/summary";
import {
	savedAtState,
	useContentEditor,
} from "@/admin/content/use-content-editor";
import { useContentFlow } from "@/admin/content/use-content-flow";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { FormBar } from "@/admin/page";
import {
	getAlbum,
	getGetAlbumQueryKey,
	useCreateAlbum,
	usePutAlbum,
} from "@/api/generated/albums/albums";
import type { Album } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";

const TITLE_MAX = 150;
const DESCRIPTION_MAX = 500;

// Everything the form edits, in the shape kept as a local draft. The photos
// are not part of it: each change to them is saved at once.
interface AlbumFields {
	title: string;
	heldOn: string;
	description: string;
}

function fieldsOf(item: Album): AlbumFields {
	return {
		title: item.title,
		heldOn: item.held_on ?? "",
		description: item.description ?? "",
	};
}

// The Album editor: `item` is null on /galeri/baru, where the photos wait for
// the first save.
export function AlbumForm({ item }: Readonly<{ item: Album | null }>) {
	const navigate = useNavigate();
	const timeZone = useTimeZone();
	const flow = useContentFlow<Album>({
		kind: "album",
		item,
		queryKey: getGetAlbumQueryKey,
		open: (saved, savedAt) =>
			void navigate({
				to: "/admin/situs/galeri/$id",
				params: { id: saved.id },
				replace: true,
				state: savedAtState(savedAt),
			}),
	});
	const create = useCreateAlbum();
	const put = usePutAlbum();
	const [initial] = useState<AlbumFields>(() =>
		item ? fieldsOf(item) : { title: "", heldOn: "", description: "" },
	);
	const [title, setTitle] = useState(initial.title);
	const [heldOn, setHeldOn] = useState(initial.heldOn);
	const [description, setDescription] = useState(initial.description);
	const readOnly = item !== null && !item.can_edit;

	const fields = useMemo<AlbumFields>(
		() => ({ title, heldOn, description }),
		[title, heldOn, description],
	);

	const write = useCallback(
		(next: AlbumFields, token: string) => {
			const data = {
				title: next.title.trim(),
				description: next.description.trim() || null,
				held_on: next.heldOn || null,
			};
			return item
				? put.mutateAsync({ id: item.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[item, put.mutateAsync, create.mutateAsync],
	);

	const editor = useContentEditor<AlbumFields, Album>({
		draftKey: `pranata:draft:galeri:${item?.id ?? "baru"}`,
		item,
		fields,
		fieldsOf,
		apply: (restored) => {
			setTitle(restored.title);
			setHeldOn(restored.heldOn);
			setDescription(restored.description);
		},
		write,
		fetchLatest: () => getAlbum(item?.id ?? ""),
		onSaved: flow.onSaved,
	});

	return (
		<EditorPage
			heading={item ? (readOnly ? "Album" : "Ubah album") : "Buat album"}
			saved={item && item.status !== "draft" ? "Tersimpan" : "Draf tersimpan"}
			savedAt={editor.savedAt}
			readOnly={readOnly}
			timeZone={timeZone}
		>
			{editor.banner}

			<EditorColumns>
				<Card>
					<CardContent className="flex flex-col gap-4">
						<Field data-invalid={editor.fieldErrors.title ? true : undefined}>
							<FieldLabel htmlFor="album-title">Judul</FieldLabel>
							<Input
								id="album-title"
								name="title"
								maxLength={TITLE_MAX}
								autoComplete="off"
								readOnly={readOnly}
								value={title}
								aria-invalid={editor.fieldErrors.title ? true : undefined}
								onChange={(event) => setTitle(event.target.value)}
							/>
							{editor.fieldErrors.title ? (
								<FieldError role="alert">{editor.fieldErrors.title}</FieldError>
							) : null}
						</Field>
						<Field data-invalid={editor.fieldErrors.held_on ? true : undefined}>
							<FieldLabel htmlFor="album-held-on">Tanggal kegiatan</FieldLabel>
							<Input
								id="album-held-on"
								name="held_on"
								type="date"
								readOnly={readOnly}
								value={heldOn}
								aria-invalid={editor.fieldErrors.held_on ? true : undefined}
								onChange={(event) => setHeldOn(event.target.value)}
							/>
							{editor.fieldErrors.held_on ? (
								<FieldError role="alert">
									{editor.fieldErrors.held_on}
								</FieldError>
							) : null}
						</Field>
						<Field
							data-invalid={editor.fieldErrors.description ? true : undefined}
						>
							<FieldLabel htmlFor="album-description">Keterangan</FieldLabel>
							<Textarea
								id="album-description"
								name="description"
								maxLength={DESCRIPTION_MAX}
								readOnly={readOnly}
								value={description}
								aria-invalid={editor.fieldErrors.description ? true : undefined}
								onChange={(event) => setDescription(event.target.value)}
							/>
							{editor.fieldErrors.description ? (
								<FieldError role="alert">
									{editor.fieldErrors.description}
								</FieldError>
							) : null}
						</Field>
					</CardContent>
				</Card>

				{item ? (
					<AlbumPhotos album={item} readOnly={readOnly} />
				) : (
					<p
						role="note"
						className="rounded-lg border bg-muted/40 p-3 text-sm/relaxed"
					>
						Isi judulnya, lalu tekan Lanjut tambah foto. Album dapat diterbitkan
						setelah berisi foto.
					</p>
				)}
			</EditorColumns>

			{editor.dialog}
			{flow.actions.dialog}

			{item ? (
				<PublicationBar
					summary={summaryOf("album", item, editor.token)}
					dirty={editor.dirty}
					onSave={editor.save}
					onChanged={(summary) => flow.changed(summary, editor.adoptToken)}
					onDeleted={() => void navigate({ to: "/admin/situs/galeri" })}
				/>
			) : (
				// Photos need a saved album, and publishing needs a photo.
				<FormBar>
					<Button
						type="button"
						disabled={editor.pending}
						onClick={() => editor.save().catch(() => undefined)}
					>
						{editor.pending ? "Menyimpan…" : "Lanjut tambah foto"}
					</Button>
				</FormBar>
			)}
		</EditorPage>
	);
}
