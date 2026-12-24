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
import {
	getAnnouncement,
	getGetAnnouncementQueryKey,
	useCreateAnnouncement,
	usePutAnnouncement,
} from "@/api/generated/announcements/announcements";
import type { Announcement } from "@/api/generated/model";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { can } from "@/lib/permissions";
import { asDoc, type RichTextDoc, sanitizeDoc } from "@/lib/rich-text";
import { toZonedInput } from "@/lib/village-time";

const TITLE_MAX = 150;
const DEFAULT_DAYS = 7;
const DAY_MS = 24 * 60 * 60 * 1000;

// Everything the form edits, in the shape kept as a local draft.
interface AnnouncementFields {
	title: string;
	body: RichTextDoc | null;
	startsOn: string;
	endsOn: string;
}

function fieldsOf(item: Announcement): AnnouncementFields {
	return {
		title: item.title,
		body: asDoc(item.body),
		startsOn: item.starts_on,
		endsOn: item.ends_on,
	};
}

// A new Announcement runs from today for a week, in the Village's time zone.
function newFields(timeZone: string): AnnouncementFields {
	const now = Date.now();
	return {
		title: "",
		body: null,
		startsOn: toZonedInput(new Date(now).toISOString(), timeZone).date,
		endsOn: toZonedInput(
			new Date(now + DEFAULT_DAYS * DAY_MS).toISOString(),
			timeZone,
		).date,
	};
}

// The Announcement editor: `item` is null on /pengumuman/baru.
export function AnnouncementForm({
	item,
}: Readonly<{ item: Announcement | null }>) {
	const navigate = useNavigate();
	const { session } = useRouteContext({ from: "/admin" });
	const timeZone = useTimeZone();
	const flow = useContentFlow<Announcement>({
		kind: "announcement",
		item,
		queryKey: getGetAnnouncementQueryKey,
		open: (saved, savedAt) =>
			void navigate({
				to: "/admin/situs/pengumuman/$id",
				params: { id: saved.id },
				replace: true,
				state: savedAtState(savedAt),
			}),
	});
	const create = useCreateAnnouncement();
	const put = usePutAnnouncement();
	const [initial] = useState(() =>
		item ? fieldsOf(item) : newFields(timeZone),
	);
	const [title, setTitle] = useState(initial.title);
	const [body, setBody] = useState<RichTextDoc | null>(initial.body);
	const [startsOn, setStartsOn] = useState(initial.startsOn);
	const [endsOn, setEndsOn] = useState(initial.endsOn);
	// Bumped to remount the rich text when other text replaces what is typed.
	const [editorKey, setEditorKey] = useState(0);
	const readOnly = item !== null && !item.can_edit;
	const canPublish = can(session, "content.publish");

	const fields = useMemo<AnnouncementFields>(
		() => ({ title, body, startsOn, endsOn }),
		[title, body, startsOn, endsOn],
	);

	const write = useCallback(
		(next: AnnouncementFields, token: string) => {
			const data = {
				title: next.title.trim(),
				body: { ...(next.body ?? sanitizeDoc(null)) },
				starts_on: next.startsOn,
				ends_on: next.endsOn,
			};
			return item
				? put.mutateAsync({ id: item.id, data: { ...data, updated_at: token } })
				: create.mutateAsync({ data });
		},
		[item, put.mutateAsync, create.mutateAsync],
	);

	const editor = useContentEditor<AnnouncementFields, Announcement>({
		draftKey: `pranata:draft:pengumuman:${item?.id ?? "baru"}`,
		item,
		fields,
		fieldsOf,
		apply: (restored) => {
			setTitle(restored.title);
			setBody(restored.body);
			setStartsOn(restored.startsOn);
			setEndsOn(restored.endsOn);
			setEditorKey((key) => key + 1);
		},
		write,
		fetchLatest: () => getAnnouncement(item?.id ?? ""),
		onSaved: flow.onSaved,
	});

	return (
		<EditorPage
			heading={
				item ? (readOnly ? "Pengumuman" : "Ubah pengumuman") : "Buat pengumuman"
			}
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
							<FieldLabel htmlFor="announcement-title">Judul</FieldLabel>
							<Input
								id="announcement-title"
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
								data-invalid={editor.fieldErrors.starts_on ? true : undefined}
							>
								<FieldLabel htmlFor="announcement-starts-on">
									Berlaku mulai
								</FieldLabel>
								<Input
									id="announcement-starts-on"
									name="starts_on"
									type="date"
									readOnly={readOnly}
									value={startsOn}
									aria-invalid={editor.fieldErrors.starts_on ? true : undefined}
									onChange={(event) => setStartsOn(event.target.value)}
								/>
								{editor.fieldErrors.starts_on ? (
									<FieldError role="alert">
										{editor.fieldErrors.starts_on}
									</FieldError>
								) : null}
							</Field>
							<Field
								data-invalid={editor.fieldErrors.ends_on ? true : undefined}
							>
								<FieldLabel htmlFor="announcement-ends-on">
									Berlaku sampai
								</FieldLabel>
								<Input
									id="announcement-ends-on"
									name="ends_on"
									type="date"
									readOnly={readOnly}
									value={endsOn}
									aria-invalid={editor.fieldErrors.ends_on ? true : undefined}
									onChange={(event) => setEndsOn(event.target.value)}
								/>
								{editor.fieldErrors.ends_on ? (
									<FieldError role="alert">
										{editor.fieldErrors.ends_on}
									</FieldError>
								) : null}
							</Field>
						</div>
						<div className="flex flex-col gap-2">
							<span className="text-sm/relaxed font-medium">Isi</span>
							<RichTextEditor
								key={editorKey}
								value={body}
								onChange={setBody}
								label="Isi"
								readOnly={readOnly}
							/>
							{editor.fieldErrors.body ? (
								<p role="alert" className="text-sm/relaxed text-destructive">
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
					summary={summaryOf("announcement", item, editor.token)}
					dirty={editor.dirty}
					onSave={editor.save}
					onChanged={(summary) => flow.changed(summary, editor.adoptToken)}
					onDeleted={() => void navigate({ to: "/admin/situs/pengumuman" })}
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
