import { useNavigate, useRouteContext } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import { EditorColumns, EditorPage } from "@/admin/content/editor-page";
import { NewContentBar, PublicationBar } from "@/admin/content/publication-bar";
import { summaryOf } from "@/admin/content/summary";
import {
	savedAtState,
	useContentEditor,
} from "@/admin/content/use-content-editor";
import { useContentFlow } from "@/admin/content/use-content-flow";
import { useTimeZone } from "@/admin/content/use-time-zone";
import type { Page, PageMenu } from "@/api/generated/model";
import {
	getGetPageQueryKey,
	getPage,
	useCreatePage,
	usePutPage,
} from "@/api/generated/pages/pages";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { PAGE_MENU_LABELS } from "@/lib/content-labels";
import { can } from "@/lib/permissions";
import { asDoc, type RichTextDoc, sanitizeDoc } from "@/lib/rich-text";

const TITLE_MAX = 150;
const MENUS = Object.keys(PAGE_MENU_LABELS) as PageMenu[];
const MENU_ITEMS = MENUS.map((menu) => ({
	value: menu,
	label: PAGE_MENU_LABELS[menu],
}));

// Everything the form edits, in the shape kept as a local draft.
interface PageFields {
	title: string;
	body: RichTextDoc | null;
	menu: PageMenu;
}

function fieldsOf(item: Page): PageFields {
	return {
		title: item.title,
		body: asDoc(item.body),
		menu: item.parent_menu,
	};
}

// The Page editor: `item` is null on /halaman/baru.
export function PageForm({ item }: Readonly<{ item: Page | null }>) {
	const navigate = useNavigate();
	const { session } = useRouteContext({ from: "/admin" });
	const timeZone = useTimeZone();
	const flow = useContentFlow<Page>({
		kind: "page",
		item,
		queryKey: getGetPageQueryKey,
		open: (saved, savedAt) =>
			void navigate({
				to: "/admin/situs/halaman/$id",
				params: { id: saved.id },
				replace: true,
				state: savedAtState(savedAt),
			}),
	});
	const create = useCreatePage();
	const put = usePutPage();
	const [initial] = useState<PageFields>(() =>
		item
			? fieldsOf(item)
			: { title: "", body: null, menu: MENUS[0] ?? "profile" },
	);
	const [title, setTitle] = useState(initial.title);
	const [body, setBody] = useState<RichTextDoc | null>(initial.body);
	const [menu, setMenu] = useState<PageMenu>(initial.menu);
	// Bumped to remount the rich text when other text replaces what is typed.
	const [editorKey, setEditorKey] = useState(0);
	const readOnly = item !== null && !item.can_edit;
	const canPublish = can(session, "content.publish");

	const fields = useMemo<PageFields>(
		() => ({ title, body, menu }),
		[title, body, menu],
	);

	const write = useCallback(
		(next: PageFields, token: string) => {
			const data = {
				title: next.title.trim(),
				body: { ...(next.body ?? sanitizeDoc(null)) },
				parent_menu: next.menu,
			};
			return item
				? put.mutateAsync({ id: item.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[item, put.mutateAsync, create.mutateAsync],
	);

	const editor = useContentEditor<PageFields, Page>({
		draftKey: `pranata:draft:halaman:${item?.id ?? "baru"}`,
		item,
		fields,
		fieldsOf,
		apply: (restored) => {
			setTitle(restored.title);
			setBody(restored.body);
			setMenu(restored.menu);
			setEditorKey((key) => key + 1);
		},
		write,
		fetchLatest: () => getPage(item?.id ?? ""),
		onSaved: flow.onSaved,
	});

	return (
		<EditorPage
			heading={item ? (readOnly ? "Halaman" : "Ubah halaman") : "Buat halaman"}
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
							<FieldLabel htmlFor="page-title">Judul</FieldLabel>
							<Input
								id="page-title"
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
						<Field
							data-invalid={editor.fieldErrors.parent_menu ? true : undefined}
						>
							<FieldLabel htmlFor="page-menu">Menu induk</FieldLabel>
							<Select
								items={MENU_ITEMS}
								value={menu}
								disabled={readOnly}
								onValueChange={(value) => value && setMenu(value)}
							>
								<SelectTrigger id="page-menu" className="w-full">
									<SelectValue />
								</SelectTrigger>
								<SelectContent>
									{MENU_ITEMS.map((option) => (
										<SelectItem key={option.value} value={option.value}>
											{option.label}
										</SelectItem>
									))}
								</SelectContent>
							</Select>
							{editor.fieldErrors.parent_menu ? (
								<FieldError role="alert">
									{editor.fieldErrors.parent_menu}
								</FieldError>
							) : null}
							<p className="text-xs text-muted-foreground">
								Menu hanya menempatkan halaman di navigasi; alamatnya tidak
								berubah.
							</p>
						</Field>
						<div className="flex flex-col gap-2">
							<span className="text-xs/relaxed font-medium">Isi</span>
							<RichTextEditor
								key={editorKey}
								value={body}
								onChange={setBody}
								label="Isi"
								readOnly={readOnly}
							/>
							{editor.fieldErrors.body ? (
								<p role="alert" className="text-xs/relaxed text-destructive">
									{editor.fieldErrors.body}
								</p>
							) : null}
						</div>
					</CardContent>
				</Card>
			</EditorColumns>

			{editor.dialog}
			{flow.actions.dialog}

			{item ? (
				<PublicationBar
					summary={summaryOf("page", item, editor.token)}
					dirty={editor.dirty}
					onSave={editor.save}
					onChanged={(summary) => flow.changed(summary, editor.adoptToken)}
					onDeleted={() => void navigate({ to: "/admin/situs/halaman" })}
				/>
			) : (
				<NewContentBar
					pending={editor.pending || flow.actions.busy}
					canPublish={canPublish}
					onSave={editor.save}
					onMove={(move) => flow.createAndMove(move, editor.save)}
				/>
			)}
		</EditorPage>
	);
}
