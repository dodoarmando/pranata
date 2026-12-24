import { useNavigate, useRouteContext } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import { CategoryCard, useCategoryChoice } from "@/admin/content/category-card";
import { CoverCard } from "@/admin/content/cover-card";
import { NewContentBar, PublicationBar } from "@/admin/content/publication-bar";
import { summaryOf } from "@/admin/content/summary";
import {
	savedAtState,
	useContentEditor,
} from "@/admin/content/use-content-editor";
import {
	EditorHeading,
	useContentFlow,
} from "@/admin/content/use-content-flow";
import { useTimeZone } from "@/admin/content/use-time-zone";
import type { MediaRef, NewsPost } from "@/api/generated/model";
import {
	getGetNewsPostQueryKey,
	getNewsPost,
	useCreateNewsPost,
	usePutNewsPost,
} from "@/api/generated/news/news";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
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

// The News Post editor: `post` is null on /berita/baru.
export function NewsPostForm({ post }: Readonly<{ post: NewsPost | null }>) {
	const navigate = useNavigate();
	const { session } = useRouteContext({ from: "/admin" });
	const timeZone = useTimeZone();
	const flow = useContentFlow<NewsPost>({
		kind: "news_post",
		item: post,
		queryKey: getGetNewsPostQueryKey,
		// A new post's screen hands over to the saved post's own.
		open: (saved, savedAt) =>
			void navigate({
				to: "/admin/situs/berita/$id",
				params: { id: saved.id },
				replace: true,
				state: savedAtState(savedAt),
			}),
	});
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

	const choice = useCategoryChoice(categoryId);

	const fields = useMemo<NewsFields>(
		() => ({ title, body, categoryId, cover, coverCaption }),
		[title, body, categoryId, cover, coverCaption],
	);

	const write = useCallback(
		(next: NewsFields, token: string) => {
			const data = {
				title: next.title.trim(),
				body: { ...(next.body ?? sanitizeDoc(null)) },
				category_id: choice.idToSend(next.categoryId),
				cover_asset_id: next.cover?.id ?? null,
				cover_caption: next.coverCaption.trim() || null,
			};
			return post
				? put.mutateAsync({ id: post.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[post, put.mutateAsync, create.mutateAsync, choice.idToSend],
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
		onSaved: flow.onSaved,
	});

	const savedLabel = post
		? post.status === "draft"
			? "Draf tersimpan"
			: "Tersimpan"
		: "Draf tersimpan";

	return (
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<EditorHeading
				heading={post ? (readOnly ? "Berita" : "Ubah berita") : "Tulis berita"}
				saved={savedLabel}
				savedAt={editor.savedAt}
				readOnly={readOnly}
				timeZone={timeZone}
			/>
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

				<div className="flex flex-col gap-4">
					<CategoryCard
						label="Kategori berita"
						choice={choice}
						onChange={setCategoryId}
						readOnly={readOnly}
						canPublish={canPublish}
						error={editor.fieldErrors.category_id}
					/>

					<CoverCard
						cover={cover}
						onChange={setCover}
						readOnly={readOnly}
						error={editor.fieldErrors.cover_asset_id}
					>
						<Field
							data-invalid={editor.fieldErrors.cover_caption ? true : undefined}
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
					</CoverCard>
				</div>
			</div>

			{editor.dialog}
			{flow.actions.dialog}

			{post ? (
				<PublicationBar
					summary={summaryOf("news_post", post, editor.token)}
					dirty={editor.dirty}
					onSave={editor.save}
					onChanged={(summary) => flow.changed(summary, editor.adoptToken)}
					onDeleted={() => void navigate({ to: "/admin/situs/berita" })}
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
	);
}
