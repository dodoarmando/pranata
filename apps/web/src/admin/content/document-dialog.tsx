import { useQueryClient } from "@tanstack/react-query";
import { useRouteContext } from "@tanstack/react-router";
import { FileUpIcon } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { NewContentBar, PublicationBar } from "@/admin/content/publication-bar";
import { summaryOf } from "@/admin/content/summary";
import { useContentEditor } from "@/admin/content/use-content-editor";
import { useContentFlow } from "@/admin/content/use-content-flow";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { errorCode } from "@/api/fetcher";
import { getListContentQueryKey } from "@/api/generated/content/content";
import {
	getGetTransparencyDocumentQueryKey,
	getTransparencyDocument,
	useCreateTransparencyDocument,
	useGetTransparencyDocument,
	usePutTransparencyDocument,
} from "@/api/generated/documents/documents";
import type { DocumentType, TransparencyDocument } from "@/api/generated/model";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { FilePicker } from "@/components/ui/file-picker";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { formatClock } from "@/lib/content-labels";
import { DOCUMENT_TYPE_LABELS, formatBytes } from "@/lib/document-types";
import { messageFor } from "@/lib/errors";
import { can } from "@/lib/permissions";
import { UploadTimeout, uploadWithProgress } from "@/lib/upload-request";

const TITLE_MAX = 150;
const DESCRIPTION_MAX = 300;
// Sent while no file is chosen: the API answers `file_not_pdf` for it.
const NO_FILE = "00000000-0000-0000-0000-000000000000";

const TYPE_ITEMS = (
	Object.entries(DOCUMENT_TYPE_LABELS) as [DocumentType, string][]
).map(([value, label]) => ({ value, label }));

// What the dialog edits: a new document, or the saved one with this id.
export type DocumentTarget = "new" | { id: string };

interface DocumentFields {
	title: string;
	type: DocumentType;
	year: string;
	description: string;
	fileId: string;
}

// The file as the form shows it; a saved document's comes from the API.
interface FileInfo {
	name: string;
	bytes: number;
}

function fieldsOf(item: TransparencyDocument): DocumentFields {
	return {
		title: item.title,
		type: item.document_type,
		year: String(item.fiscal_year),
		description: item.description ?? "",
		fileId: item.file.id,
	};
}

// The Transparency Document editor in a dialog (D-23): it has no route of its
// own, but the draft, stale-write and publication wiring are the routes'.
export function DocumentDialog({
	target,
	onClose,
	onOpenItem,
}: Readonly<{
	target: DocumentTarget | null;
	onClose: () => void;
	onOpenItem: (id: string) => void;
}>) {
	return (
		<Dialog
			open={target !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg">
				{target === "new" ? (
					<DocumentForm
						key="new"
						item={null}
						onClose={onClose}
						onOpenItem={onOpenItem}
					/>
				) : target ? (
					<ExistingDocument
						key={target.id}
						id={target.id}
						onClose={onClose}
						onOpenItem={onOpenItem}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

type BodyProps = Readonly<{
	item: TransparencyDocument | null;
	onClose: () => void;
	onOpenItem: (id: string) => void;
}>;

// The document is read again when the dialog opens, never from the list's or
// an earlier open's cache.
function ExistingDocument({
	id,
	onClose,
	onOpenItem,
}: Readonly<{
	id: string;
	onClose: () => void;
	onOpenItem: (id: string) => void;
}>) {
	const document = useGetTransparencyDocument(id, FRESH_DETAIL);
	return (
		<>
			{/* The form brings its own heading. */}
			{document.data ? null : (
				<DialogHeader>
					<DialogTitle>Dokumen transparansi</DialogTitle>
					<DialogDescription>Berkas PDF dan keterangannya.</DialogDescription>
				</DialogHeader>
			)}
			<ContentDetail query={document}>
				{(item) => (
					<DocumentForm
						key={item.id}
						item={item}
						onClose={onClose}
						onOpenItem={onOpenItem}
					/>
				)}
			</ContentDetail>
		</>
	);
}

function uploadError(error: unknown): string {
	if (error instanceof UploadTimeout) return messageFor("upload_timeout");
	const code = errorCode(error);
	if (code === "unsupported_media_type") return messageFor("file_not_pdf");
	return messageFor(code ?? "upload_poll_gave_up");
}

function DocumentForm({ item, onClose, onOpenItem }: BodyProps) {
	const { session } = useRouteContext({ from: "/admin" });
	const queryClient = useQueryClient();
	const timeZone = useTimeZone();
	const flow = useContentFlow<TransparencyDocument>({
		kind: "transparency_document",
		item,
		queryKey: getGetTransparencyDocumentQueryKey,
		open: (saved) => onOpenItem(saved.id),
		onMoved: onClose,
	});
	const create = useCreateTransparencyDocument();
	const put = usePutTransparencyDocument();
	const [initial] = useState<DocumentFields>(() =>
		item
			? fieldsOf(item)
			: {
					title: "",
					type: "apbdes",
					year: String(new Date().getFullYear()),
					description: "",
					fileId: "",
				},
	);
	const [title, setTitle] = useState(initial.title);
	const [type, setType] = useState(initial.type);
	const [year, setYear] = useState(initial.year);
	const [description, setDescription] = useState(initial.description);
	const [fileId, setFileId] = useState(initial.fileId);
	const [file, setFile] = useState<FileInfo | null>(
		item ? { name: item.file.original_name, bytes: item.file.bytes } : null,
	);
	const [fraction, setFraction] = useState<number | null>(null);
	const [uploadFailure, setUploadFailure] = useState<string | null>(null);
	const abort = useRef<AbortController | null>(null);
	const readOnly = item !== null && !item.can_edit;
	const canPublish = can(session, "content.publish");

	useEffect(() => {
		abort.current = new AbortController();
		return () => abort.current?.abort();
	}, []);

	const fields = useMemo<DocumentFields>(
		() => ({ title, type, year, description, fileId }),
		[title, type, year, description, fileId],
	);

	const write = useCallback(
		(next: DocumentFields, token: string) => {
			const data = {
				title: next.title.trim(),
				document_type: next.type,
				fiscal_year: Number(next.year),
				description: next.description.trim() || null,
				file_asset_id: next.fileId || NO_FILE,
			};
			return item
				? put.mutateAsync({ id: item.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[item, put.mutateAsync, create.mutateAsync],
	);

	const editor = useContentEditor<DocumentFields, TransparencyDocument>({
		draftKey: `pranata:draft:dokumen:${item?.id ?? "baru"}`,
		item,
		fields,
		fieldsOf,
		apply: (restored) => {
			setTitle(restored.title);
			setType(restored.type);
			setYear(restored.year);
			setDescription(restored.description);
			setFileId(restored.fileId);
		},
		write,
		fetchLatest: () => getTransparencyDocument(item?.id ?? ""),
		onSaved: (saved, savedAt) => {
			flow.onSaved(saved, savedAt);
			// The saved file is the one the form shows.
			setFile({ name: saved.file.original_name, bytes: saved.file.bytes });
			void queryClient.invalidateQueries({
				queryKey: getListContentQueryKey(),
			});
		},
	});

	async function upload(files: File[]) {
		const picked = files[0];
		const signal = abort.current?.signal;
		if (!picked || !signal) return;
		setUploadFailure(null);
		setFraction(0);
		try {
			const created = await uploadWithProgress(
				picked,
				picked.name,
				"document",
				{
					signal,
					onProgress: setFraction,
				},
			);
			setFileId(created.id);
			editor.clearError("file_asset_id");
			setFile({ name: picked.name, bytes: picked.size });
		} catch (error) {
			if (!signal.aborted) setUploadFailure(uploadError(error));
		} finally {
			if (!signal.aborted) setFraction(null);
		}
	}

	const fileError = uploadFailure ?? editor.fieldErrors.file_asset_id;

	return (
		<div className="flex flex-col gap-4">
			<DialogHeader>
				<DialogTitle>
					{item
						? readOnly
							? "Dokumen transparansi"
							: "Ubah dokumen"
						: "Unggah dokumen"}
				</DialogTitle>
				<DialogDescription>
					{editor.savedAt
						? `${item && item.status !== "draft" ? "Tersimpan" : "Draf tersimpan"} · ${formatClock(editor.savedAt, timeZone)}`
						: "Berkas PDF dan keterangannya."}
				</DialogDescription>
			</DialogHeader>
			{readOnly ? (
				<p
					role="note"
					className="rounded-lg border bg-muted/40 p-3 text-sm/relaxed"
				>
					{messageFor("content_not_editable")}
				</p>
			) : null}
			{editor.banner}

			<Field data-invalid={fileError ? true : undefined}>
				<FieldLabel>Berkas PDF</FieldLabel>
				<div className="flex flex-wrap items-center gap-3">
					{readOnly ? null : (
						<FilePicker
							accept=".pdf,application/pdf"
							variant="outline"
							disabled={fraction !== null}
							onFiles={(picked) => void upload(picked)}
						>
							<FileUpIcon data-icon="inline-start" />
							{file ? "Ganti berkas" : "Pilih berkas PDF"}
						</FilePicker>
					)}
					{file ? (
						<span className="min-w-0 truncate text-sm/relaxed">
							{file.name}{" "}
							<span className="text-muted-foreground">
								({formatBytes(file.bytes)})
							</span>
						</span>
					) : null}
				</div>
				{fraction !== null ? (
					<Progress
						value={Math.round(fraction * 100)}
						aria-label="Kemajuan unggah berkas"
					/>
				) : null}
				{fileError ? <FieldError role="alert">{fileError}</FieldError> : null}
			</Field>
			<Field data-invalid={editor.fieldErrors.title ? true : undefined}>
				<FieldLabel htmlFor="document-title">Judul</FieldLabel>
				<Input
					id="document-title"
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
			<div className="grid gap-4 sm:grid-cols-2">
				<Field
					data-invalid={editor.fieldErrors.document_type ? true : undefined}
				>
					<FieldLabel htmlFor="document-type">Jenis</FieldLabel>
					<Select
						items={TYPE_ITEMS}
						value={type}
						disabled={readOnly}
						onValueChange={(value) => value && setType(value)}
					>
						<SelectTrigger id="document-type" className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{TYPE_ITEMS.map((option) => (
								<SelectItem key={option.value} value={option.value}>
									{option.label}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
					{editor.fieldErrors.document_type ? (
						<FieldError role="alert">
							{editor.fieldErrors.document_type}
						</FieldError>
					) : null}
				</Field>
				<Field data-invalid={editor.fieldErrors.fiscal_year ? true : undefined}>
					<FieldLabel htmlFor="document-year">Tahun anggaran</FieldLabel>
					<Input
						id="document-year"
						name="fiscal_year"
						type="text"
						inputMode="numeric"
						maxLength={4}
						autoComplete="off"
						readOnly={readOnly}
						value={year}
						aria-invalid={editor.fieldErrors.fiscal_year ? true : undefined}
						onChange={(event) => setYear(event.target.value)}
					/>
					{editor.fieldErrors.fiscal_year ? (
						<FieldError role="alert">
							{editor.fieldErrors.fiscal_year}
						</FieldError>
					) : null}
				</Field>
			</div>
			<Field data-invalid={editor.fieldErrors.description ? true : undefined}>
				<FieldLabel htmlFor="document-description">Keterangan</FieldLabel>
				<Textarea
					id="document-description"
					name="description"
					maxLength={DESCRIPTION_MAX}
					readOnly={readOnly}
					value={description}
					aria-invalid={editor.fieldErrors.description ? true : undefined}
					onChange={(event) => setDescription(event.target.value)}
				/>
				{editor.fieldErrors.description ? (
					<FieldError role="alert">{editor.fieldErrors.description}</FieldError>
				) : null}
			</Field>

			{editor.dialog}
			{flow.actions.dialog}

			<div className="border-t pt-4">
				{item ? (
					<PublicationBar
						summary={summaryOf("transparency_document", item, editor.token)}
						dirty={editor.dirty}
						onSave={editor.save}
						onChanged={(summary) => {
							const moved = summary.status !== item.status;
							flow.changed(summary, editor.adoptToken);
							// Published or submitted: nothing is left to do here.
							if (moved && summary.status !== "draft") onClose();
						}}
						onDeleted={onClose}
					/>
				) : (
					<NewContentBar
						pending={editor.pending || flow.actions.busy || fraction !== null}
						canPublish={canPublish}
						onSave={editor.save}
						onMove={(move) => flow.createAndMove(move, editor.save)}
					/>
				)}
			</div>
		</div>
	);
}
