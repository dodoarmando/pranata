import { useQueryClient } from "@tanstack/react-query";
import { useRouteContext } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { NewContentBar, PublicationBar } from "@/admin/content/publication-bar";
import { summaryOf } from "@/admin/content/summary";
import { useContentEditor } from "@/admin/content/use-content-editor";
import { useContentFlow } from "@/admin/content/use-content-flow";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { errorCode } from "@/api/fetcher";
import {
	getListContactCategoriesQueryKey,
	useCreateContactCategory,
	useListContactCategories,
} from "@/api/generated/categories/categories";
import {
	getGetImportantContactQueryKey,
	getImportantContact,
	useCreateImportantContact,
	useGetImportantContact,
	usePutImportantContact,
} from "@/api/generated/contacts/contacts";
import { getListContentQueryKey } from "@/api/generated/content/content";
import type { ContactCategory, ImportantContact } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import {
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { formatClock } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { can } from "@/lib/permissions";

const NAME_MAX = 150;
const PHONE_MAX = 20;
const DESCRIPTION_MAX = 200;

// What the dialog edits: a new contact, or the saved one with this id.
export type ContactTarget = "new" | { id: string };

// Everything the form edits, in the shape kept as a local draft.
interface ContactFields {
	title: string;
	phone: string;
	category: string;
	description: string;
}

function fieldsOf(item: ImportantContact): ContactFields {
	return {
		title: item.title,
		phone: item.phone,
		category: item.contact_category_id,
		description: item.description ?? "",
	};
}

// The Important Contact editor in a dialog: it has no route of its own, but
// the draft, stale-write and publication wiring are the routes' (D-23).
// `onOpenItem` moves a new contact's dialog to the saved contact's.
export function ContactDialog({
	target,
	onClose,
	onOpenItem,
}: Readonly<{
	target: ContactTarget | null;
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
					<ContactCategories
						key="new"
						item={null}
						onClose={onClose}
						onOpenItem={onOpenItem}
					/>
				) : target ? (
					<ExistingContact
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
	item: ImportantContact | null;
	onClose: () => void;
	onOpenItem: (id: string) => void;
}>;

// The contact is read again when the dialog opens, never from the list's or an
// earlier open's cache.
function ExistingContact({
	id,
	onClose,
	onOpenItem,
}: Readonly<{
	id: string;
	onClose: () => void;
	onOpenItem: (id: string) => void;
}>) {
	const contact = useGetImportantContact(id, FRESH_DETAIL);
	return (
		<>
			{/* The form brings its own heading. */}
			{contact.data ? null : (
				<DialogHeader>
					<DialogTitle>Kontak penting</DialogTitle>
					<DialogDescription>Nama, nomor dan kategorinya.</DialogDescription>
				</DialogHeader>
			)}
			<ContentDetail query={contact}>
				{(item) => (
					<ContactCategories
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

function ContactCategories(props: BodyProps) {
	const { session } = useRouteContext({ from: "/admin" });
	const canManage = can(session, "content.publish");
	const categories = useListContactCategories();
	if (categories.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(categories.error.messageCode)}
			</p>
		);
	}
	if (!categories.data) return <Skeleton className="h-64 w-full" />;
	if (categories.data.length === 0) {
		return (
			<>
				<DialogHeader>
					<DialogTitle>Tambah kontak</DialogTitle>
					<DialogDescription>
						Kontak dikelompokkan per kategori.
					</DialogDescription>
				</DialogHeader>
				{canManage ? (
					<FirstCategory />
				) : (
					<p
						role="note"
						className="rounded-lg border bg-muted/40 p-3 text-sm/relaxed"
					>
						Belum ada kategori kontak. Minta penerbit menambahkan kategori
						kontak lebih dulu.
					</p>
				)}
			</>
		);
	}
	return <ContactForm {...props} categories={categories.data} />;
}

// Contacts stand in categories, and a new village has none: the first one is
// made here, and the form for the contact follows.
function FirstCategory() {
	const queryClient = useQueryClient();
	const create = useCreateContactCategory();
	const [name, setName] = useState("Darurat");
	const [error, setError] = useState<string | null>(null);

	async function submit() {
		setError(null);
		try {
			await create.mutateAsync({ data: { name: name.trim() } });
			await queryClient.invalidateQueries({
				queryKey: getListContactCategoriesQueryKey(),
			});
		} catch (cause) {
			setError(messageFor(errorCode(cause) ?? "internal_error"));
		}
	}

	return (
		<form
			className="grid gap-4"
			onSubmit={(event) => {
				event.preventDefault();
				void submit();
			}}
		>
			<Field data-invalid={error ? true : undefined}>
				<FieldLabel htmlFor="first-category">Nama kategori pertama</FieldLabel>
				<Input
					id="first-category"
					autoComplete="off"
					maxLength={50}
					value={name}
					aria-invalid={error ? true : undefined}
					onChange={(event) => setName(event.target.value)}
				/>
				<FieldDescription>
					Misalnya Darurat, Kesehatan, atau Pemerintahan. Kategori lain dapat
					ditambahkan kapan saja.
				</FieldDescription>
				{error ? <FieldError role="alert">{error}</FieldError> : null}
			</Field>
			<Button
				type="submit"
				className="justify-self-start"
				disabled={create.isPending || name.trim() === ""}
			>
				{create.isPending ? "Menyimpan…" : "Lanjut isi kontak"}
			</Button>
		</form>
	);
}

function ContactForm({
	item,
	categories,
	onClose,
	onOpenItem,
}: BodyProps & Readonly<{ categories: ContactCategory[] }>) {
	const { session } = useRouteContext({ from: "/admin" });
	const queryClient = useQueryClient();
	const timeZone = useTimeZone();
	const flow = useContentFlow<ImportantContact>({
		kind: "important_contact",
		item,
		queryKey: getGetImportantContactQueryKey,
		open: (saved) => onOpenItem(saved.id),
		onMoved: onClose,
	});
	const create = useCreateImportantContact();
	const put = usePutImportantContact();
	const [initial] = useState<ContactFields>(() =>
		item
			? fieldsOf(item)
			: {
					title: "",
					phone: "",
					category: categories[0]?.id ?? "",
					description: "",
				},
	);
	const [title, setTitle] = useState(initial.title);
	const [phone, setPhone] = useState(initial.phone);
	const [category, setCategory] = useState(initial.category);
	const [description, setDescription] = useState(initial.description);
	const readOnly = item !== null && !item.can_edit;
	const canPublish = can(session, "content.publish");
	const categoryItems = useMemo(
		() => categories.map((entry) => ({ value: entry.id, label: entry.name })),
		[categories],
	);

	const fields = useMemo<ContactFields>(
		() => ({ title, phone, category, description }),
		[title, phone, category, description],
	);

	const write = useCallback(
		(next: ContactFields, token: string) => {
			const data = {
				title: next.title.trim(),
				phone: next.phone.trim(),
				description: next.description.trim() || null,
				contact_category_id: next.category,
			};
			return item
				? put.mutateAsync({ id: item.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[item, put.mutateAsync, create.mutateAsync],
	);

	const editor = useContentEditor<ContactFields, ImportantContact>({
		draftKey: `pranata:draft:kontak:${item?.id ?? "baru"}`,
		item,
		fields,
		fieldsOf,
		apply: (restored) => {
			setTitle(restored.title);
			setPhone(restored.phone);
			setCategory(restored.category);
			setDescription(restored.description);
		},
		write,
		fetchLatest: () => getImportantContact(item?.id ?? ""),
		onSaved: (saved, savedAt) => {
			flow.onSaved(saved, savedAt);
			void queryClient.invalidateQueries({
				queryKey: getListContentQueryKey(),
			});
		},
	});

	return (
		<div className="flex flex-col gap-4">
			<DialogHeader>
				<DialogTitle>
					{item
						? readOnly
							? "Kontak penting"
							: "Ubah kontak"
						: "Tambah kontak"}
				</DialogTitle>
				<DialogDescription>
					{editor.savedAt
						? `${item && item.status !== "draft" ? "Tersimpan" : "Draf tersimpan"} · ${formatClock(editor.savedAt, timeZone)}`
						: "Nama, nomor dan kategorinya."}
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

			<Field data-invalid={editor.fieldErrors.title ? true : undefined}>
				<FieldLabel htmlFor="contact-name">Nama</FieldLabel>
				<Input
					id="contact-name"
					name="title"
					maxLength={NAME_MAX}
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
			<Field data-invalid={editor.fieldErrors.phone ? true : undefined}>
				<FieldLabel htmlFor="contact-phone">Telepon</FieldLabel>
				<Input
					id="contact-phone"
					name="phone"
					type="text"
					inputMode="tel"
					maxLength={PHONE_MAX}
					autoComplete="off"
					readOnly={readOnly}
					value={phone}
					aria-invalid={editor.fieldErrors.phone ? true : undefined}
					onChange={(event) => setPhone(event.target.value)}
				/>
				{editor.fieldErrors.phone ? (
					<FieldError role="alert">{editor.fieldErrors.phone}</FieldError>
				) : null}
			</Field>
			<Field
				data-invalid={editor.fieldErrors.contact_category_id ? true : undefined}
			>
				<FieldLabel htmlFor="contact-category">Kategori</FieldLabel>
				<Select
					items={categoryItems}
					value={category}
					disabled={readOnly}
					onValueChange={(value) => value && setCategory(value)}
				>
					<SelectTrigger id="contact-category" className="w-full">
						<SelectValue placeholder="Pilih kategori" />
					</SelectTrigger>
					<SelectContent>
						{categoryItems.map((option) => (
							<SelectItem key={option.value} value={option.value}>
								{option.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
				{editor.fieldErrors.contact_category_id ? (
					<FieldError role="alert">
						{editor.fieldErrors.contact_category_id}
					</FieldError>
				) : null}
			</Field>
			<Field data-invalid={editor.fieldErrors.description ? true : undefined}>
				<FieldLabel htmlFor="contact-description">Keterangan</FieldLabel>
				<Textarea
					id="contact-description"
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
						summary={summaryOf("important_contact", item, editor.token)}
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
						pending={editor.pending || flow.actions.busy}
						canPublish={canPublish}
						onSave={editor.save}
						onMove={(move) => flow.createAndMove(move, editor.save)}
					/>
				)}
			</div>
		</div>
	);
}
