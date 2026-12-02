import { useQueryClient } from "@tanstack/react-query";
import { useNavigate, useRouteContext } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import {
	CategoryListDialog,
	NEWS_CATEGORY_HOOKS,
} from "@/admin/content/category-list-dialog";
import { NewContentBar, PublicationBar } from "@/admin/content/publication-bar";
import {
	savedAtState,
	useContentEditor,
} from "@/admin/content/use-content-editor";
import { useTimeZone } from "@/admin/content/use-time-zone";
import { useListCategories } from "@/api/generated/categories/categories";
import type { ContentSummary, MediaRef, NewsPost } from "@/api/generated/model";
import {
	getGetNewsPostQueryKey,
	getNewsPost,
	useCreateNewsPost,
	usePutNewsPost,
} from "@/api/generated/news/news";
import { ImageUpload } from "@/components/image-upload";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { formatClock } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";
import { can } from "@/lib/permissions";
import { asDoc, type RichTextDoc, sanitizeDoc } from "@/lib/rich-text";

const TITLE_MAX = 150;
const CAPTION_MAX = 200;

// Everything the form edits, in the shape kept as a local draft.
interface NewsFields {
	title: string;
	body: RichTextDoc | null;
	// null until picked: the built-in "Umum" then.
	categoryId: string | null;
	cover: MediaRef | null;
	coverCaption: string;
}

const EMPTY: NewsFields = {
	title: "",
	body: null,
	categoryId: null,
	cover: null,
	coverCaption: "",
};

function fieldsOf(post: NewsPost): NewsFields {
	return {
		title: post.title,
		body: asDoc(post.body),
		categoryId: post.category.id,
		cover: post.cover ?? null,
		coverCaption: post.cover_caption ?? "",
	};
}

function summaryOf(post: NewsPost, token: string): ContentSummary {
	return {
		id: post.id,
		kind: "news_post",
		status: post.status,
		title: post.title,
		slug: post.slug ?? null,
		author: post.author,
		can_edit: post.can_edit,
		cancelled: false,
		category: post.category,
		first_published_at: post.first_published_at ?? null,
		updated_at: token,
	};
}

// A move between statuses or a new address answers with the item's summary;
// the editor keeps what that changes.
function withSummary(post: NewsPost, summary: ContentSummary): NewsPost {
	return {
		...post,
		status: summary.status,
		slug: summary.slug ?? null,
		first_published_at: summary.first_published_at ?? null,
		can_edit: summary.can_edit,
		updated_at: summary.updated_at,
	};
}

// The News Post editor: `post` is null on /berita/baru.
export function NewsPostForm({ post }: Readonly<{ post: NewsPost | null }>) {
	const navigate = useNavigate();
	const queryClient = useQueryClient();
	const { session } = useRouteContext({ from: "/admin" });
	const timeZone = useTimeZone();
	const categories = useListCategories();
	const create = useCreateNewsPost();
	const put = usePutNewsPost();
	const [title, setTitle] = useState(post?.title ?? EMPTY.title);
	const [body, setBody] = useState<RichTextDoc | null>(
		post ? asDoc(post.body) : EMPTY.body,
	);
	const [categoryId, setCategoryId] = useState<string | null>(
		post?.category.id ?? EMPTY.categoryId,
	);
	const [cover, setCover] = useState<MediaRef | null>(post?.cover ?? null);
	const [coverCaption, setCoverCaption] = useState(
		post?.cover_caption ?? EMPTY.coverCaption,
	);
	// Bumped to remount the rich text when other text replaces what is typed.
	const [editorKey, setEditorKey] = useState(0);
	const readOnly = post !== null && !post.can_edit;
	const canPublish = can(session, "content.publish");

	// The built-in "Umum" stands in until a category is picked, and for one
	// that was deleted meanwhile.
	const list = categories.data ?? [];
	const selected =
		list.find((category) => category.id === categoryId) ??
		list.find((category) => category.is_builtin);

	const fields = useMemo<NewsFields>(
		() => ({ title, body, categoryId, cover, coverCaption }),
		[title, body, categoryId, cover, coverCaption],
	);

	const write = useCallback(
		(next: NewsFields, token: string) => {
			const data = {
				title: next.title.trim(),
				body: { ...(next.body ?? sanitizeDoc(null)) },
				category_id: next.categoryId && selected ? selected.id : null,
				cover_asset_id: next.cover?.id ?? null,
				cover_caption: next.coverCaption.trim() || null,
			};
			return post
				? put.mutateAsync({ id: post.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[post, put.mutateAsync, create.mutateAsync, selected],
	);

	const editor = useContentEditor<NewsFields, NewsPost>({
		draftKey: `pranata:draft:berita:${post?.id ?? "baru"}`,
		item: post,
		fields,
		fieldsOf,
		apply: (restored) => {
			setTitle(restored.title);
			setBody(restored.body);
			setCategoryId(restored.categoryId);
			setCover(restored.cover);
			setCoverCaption(restored.coverCaption);
			setEditorKey((key) => key + 1);
		},
		write,
		fetchLatest: () => getNewsPost(post?.id ?? ""),
		onSaved: (saved, savedAt) => {
			queryClient.setQueryData(getGetNewsPostQueryKey(saved.id), saved);
			if (!post) {
				void navigate({
					to: "/admin/situs/berita/$id",
					params: { id: saved.id },
					replace: true,
					state: savedAtState(savedAt),
				});
			}
		},
	});

	function changed(summary: ContentSummary) {
		if (!post) return;
		editor.adoptToken(summary.updated_at);
		queryClient.setQueryData(
			getGetNewsPostQueryKey(post.id),
			withSummary(post, summary),
		);
	}

	const coverVariant = cover ? pickVariant(cover.variants) : undefined;
	const savedLabel = post
		? post.status === "draft"
			? "Draf tersimpan"
			: "Tersimpan"
		: "Draf tersimpan";

	return (
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<div>
				<h2 className="text-2xl font-semibold">
					{post ? (readOnly ? "Berita" : "Ubah berita") : "Tulis berita"}
				</h2>
				{editor.savedAt ? (
					<p className="text-sm text-muted-foreground">
						{savedLabel} · {formatClock(editor.savedAt, timeZone)}
					</p>
				) : null}
			</div>

			{readOnly ? (
				<p role="note" className="rounded-lg border bg-muted/40 p-3 text-sm">
					{messageFor("content_not_editable")}
				</p>
			) : null}
			{editor.banner}

			<div className="grid items-start gap-4 md:grid-cols-[1fr_20rem]">
				<Card>
					<CardContent className="flex flex-col gap-4">
						<Field data-invalid={editor.fieldErrors.title ? true : undefined}>
							<FieldLabel htmlFor="news-title">Judul</FieldLabel>
							<Input
								id="news-title"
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
						<div className="flex flex-col gap-2">
							<span className="text-sm font-medium">Isi</span>
							<RichTextEditor
								key={editorKey}
								value={body}
								onChange={setBody}
								label="Isi"
								readOnly={readOnly}
							/>
							{editor.fieldErrors.body ? (
								<p role="alert" className="text-sm text-destructive">
									{editor.fieldErrors.body}
								</p>
							) : null}
						</div>
					</CardContent>
				</Card>

				<div className="flex flex-col gap-4">
					<Card>
						<CardHeader>
							<CardTitle>Kategori berita</CardTitle>
						</CardHeader>
						<CardContent className="flex flex-col gap-2">
							<Select
								items={list.map((category) => ({
									value: category.id,
									label: category.name,
								}))}
								value={selected?.id ?? null}
								disabled={readOnly}
								onValueChange={(value) => setCategoryId(value)}
							>
								<SelectTrigger aria-label="Kategori berita" className="w-full">
									<SelectValue placeholder="Pilih kategori" />
								</SelectTrigger>
								<SelectContent>
									{list.map((category) => (
										<SelectItem key={category.id} value={category.id}>
											{category.name}
										</SelectItem>
									))}
								</SelectContent>
							</Select>
							{editor.fieldErrors.category_id ? (
								<p role="alert" className="text-sm text-destructive">
									{editor.fieldErrors.category_id}
								</p>
							) : null}
							{canPublish ? (
								<div>
									<CategoryListDialog
										title="Kelola kategori berita"
										hooks={NEWS_CATEGORY_HOOKS}
									/>
								</div>
							) : null}
						</CardContent>
					</Card>

					<Card>
						<CardHeader>
							<CardTitle>Foto sampul</CardTitle>
							<CardDescription>
								JPEG, PNG atau WebP, maksimal 10 MB.
							</CardDescription>
						</CardHeader>
						<CardContent className="flex flex-col gap-4">
							{coverVariant ? (
								<img
									src={coverVariant.url}
									alt="Foto sampul saat ini"
									className="max-h-48 w-full rounded-lg object-cover"
								/>
							) : null}
							{readOnly ? (
								coverVariant ? null : (
									<p className="text-sm text-muted-foreground">
										Belum ada foto sampul.
									</p>
								)
							) : (
								<>
									<ImageUpload
										multiple={false}
										label={cover ? "Ganti foto sampul" : "Unggah foto sampul"}
										onUploaded={(asset) =>
											setCover({ id: asset.id, variants: asset.variants })
										}
									/>
									{cover ? (
										<div>
											<Button
												type="button"
												variant="ghost"
												size="sm"
												onClick={() => setCover(null)}
											>
												Hapus foto sampul
											</Button>
										</div>
									) : null}
								</>
							)}
							{editor.fieldErrors.cover_asset_id ? (
								<p role="alert" className="text-sm text-destructive">
									{editor.fieldErrors.cover_asset_id}
								</p>
							) : null}
							<Field
								data-invalid={
									editor.fieldErrors.cover_caption ? true : undefined
								}
							>
								<FieldLabel htmlFor="news-cover-caption">
									Keterangan foto
								</FieldLabel>
								<Input
									id="news-cover-caption"
									name="cover_caption"
									maxLength={CAPTION_MAX}
									autoComplete="off"
									readOnly={readOnly}
									value={coverCaption}
									aria-invalid={
										editor.fieldErrors.cover_caption ? true : undefined
									}
									onChange={(event) => setCoverCaption(event.target.value)}
								/>
								{editor.fieldErrors.cover_caption ? (
									<FieldError role="alert">
										{editor.fieldErrors.cover_caption}
									</FieldError>
								) : null}
							</Field>
						</CardContent>
					</Card>
				</div>
			</div>

			{editor.dialog}

			{post ? (
				<PublicationBar
					summary={summaryOf(post, editor.token)}
					dirty={editor.dirty}
					onSave={editor.save}
					onChanged={changed}
					onDeleted={() => void navigate({ to: "/admin/situs/berita" })}
				/>
			) : (
				<NewContentBar pending={editor.pending} onSave={editor.save} />
			)}
		</div>
	);
}
