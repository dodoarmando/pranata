import { useNavigate, useRouteContext } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import { CategoryCard, useCategoryChoice } from "@/admin/content/category-card";
import { CoverCard } from "@/admin/content/cover-card";
import { EditorColumns, EditorPage } from "@/admin/content/editor-page";
import { NewContentBar, PublicationBar } from "@/admin/content/publication-bar";
import { summaryOf } from "@/admin/content/summary";
import {
	savedAtState,
	useContentEditor,
} from "@/admin/content/use-content-editor";
import { useContentFlow } from "@/admin/content/use-content-flow";
import { useEventCancel } from "@/admin/content/use-event-cancel";
import { useVillageTimeZone } from "@/admin/content/use-time-zone";
import { AdminPage, PageLoading } from "@/admin/page";
import { ApiError } from "@/api/fetcher";
import {
	getEvent,
	getGetEventQueryKey,
	useCreateEvent,
	usePutEvent,
} from "@/api/generated/events/events";
import type { Event, MediaRef } from "@/api/generated/model";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent } from "@/components/ui/card";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { messageFor } from "@/lib/errors";
import { can } from "@/lib/permissions";
import { asDoc, type RichTextDoc, sanitizeDoc } from "@/lib/rich-text";
import {
	fromZonedInput,
	shiftEnd,
	toZonedInput,
	zoneAbbreviation,
} from "@/lib/village-time";

const TITLE_MAX = 150;
const LOCATION_MAX = 150;
const DEFAULT_START = "08:00";
const DEFAULT_END = "10:00";

// Everything the form edits, in the shape kept as a local draft. Times are
// the Village's clock, as the inputs hold them.
interface EventFields {
	title: string;
	location: string;
	startDate: string;
	startTime: string;
	endDate: string;
	endTime: string;
	body: RichTextDoc | null;
	categoryId: string | null;
	cover: MediaRef | null;
}

function fieldsOf(event: Event, zone: string): EventFields {
	const start = toZonedInput(event.starts_at, zone);
	const end = toZonedInput(event.ends_at, zone);
	return {
		title: event.title,
		location: event.location,
		startDate: start.date,
		startTime: start.time,
		endDate: end.date,
		endTime: end.time,
		body: asDoc(event.body),
		categoryId: event.category.id,
		cover: event.cover ?? null,
	};
}

// A new Event is today, 08.00 to 10.00.
function newFields(zone: string): EventFields {
	const today = toZonedInput(new Date().toISOString(), zone).date;
	return {
		title: "",
		location: "",
		startDate: today,
		startTime: DEFAULT_START,
		endDate: today,
		endTime: DEFAULT_END,
		body: null,
		categoryId: null,
		cover: null,
	};
}

// A cleared date or time would make a malformed instant, which the API
// refuses as unreadable JSON: stop here and say which field is empty.
function requireClock(next: EventFields) {
	const missing = [
		next.startDate && next.startTime ? null : "starts_at",
		next.endDate && next.endTime ? null : "ends_at",
	].filter((field) => field !== null);
	if (missing.length === 0) return;
	throw new ApiError(422, {
		type: "about:blank",
		title: "Validation failed",
		status: 422,
		code: "validation_failed",
		errors: missing.map((field) => ({ field, code: "required" })),
	});
}

// Waits for the Village's time zone, which every input of the form is read in.
export function EventForm({ event }: Readonly<{ event: Event | null }>) {
	const zone = useVillageTimeZone();
	if (!zone) {
		return (
			<AdminPage title={event ? "Ubah agenda" : "Tambah agenda"}>
				<PageLoading />
			</AdminPage>
		);
	}
	return <EventEditor event={event} zone={zone} />;
}

// The Event editor: `event` is null on /agenda/baru.
function EventEditor({
	event,
	zone,
}: Readonly<{ event: Event | null; zone: string }>) {
	const navigate = useNavigate();
	const { session } = useRouteContext({ from: "/admin" });
	const flow = useContentFlow<Event>({
		kind: "event",
		item: event,
		queryKey: getGetEventQueryKey,
		open: (saved, savedAt) =>
			void navigate({
				to: "/admin/situs/agenda/$id",
				params: { id: saved.id },
				replace: true,
				state: savedAtState(savedAt),
			}),
	});
	const cancellation = useEventCancel((result) =>
		flow.replace(result, editor.adoptToken),
	);
	const create = useCreateEvent();
	const put = usePutEvent();
	const [initial] = useState(() =>
		event ? fieldsOf(event, zone) : newFields(zone),
	);
	const [title, setTitle] = useState(initial.title);
	const [location, setLocation] = useState(initial.location);
	const [startDate, setStartDate] = useState(initial.startDate);
	const [startTime, setStartTime] = useState(initial.startTime);
	const [endDate, setEndDate] = useState(initial.endDate);
	const [endTime, setEndTime] = useState(initial.endTime);
	const [body, setBody] = useState<RichTextDoc | null>(initial.body);
	const [categoryId, setCategoryId] = useState<string | null>(
		initial.categoryId,
	);
	const [cover, setCover] = useState<MediaRef | null>(initial.cover);
	// Bumped to remount the rich text when other text replaces what is typed.
	const [editorKey, setEditorKey] = useState(0);
	const readOnly = event !== null && !event.can_edit;
	const canPublish = can(session, "content.publish");
	const abbreviation = zoneAbbreviation(zone);

	const choice = useCategoryChoice(categoryId);

	const fields = useMemo<EventFields>(
		() => ({
			title,
			location,
			startDate,
			startTime,
			endDate,
			endTime,
			body,
			categoryId,
			cover,
		}),
		[
			title,
			location,
			startDate,
			startTime,
			endDate,
			endTime,
			body,
			categoryId,
			cover,
		],
	);

	const write = useCallback(
		(next: EventFields, token: string) => {
			requireClock(next);
			const data = {
				title: next.title.trim(),
				body: { ...(next.body ?? sanitizeDoc(null)) },
				category_id: choice.idToSend(next.categoryId),
				cover_asset_id: next.cover?.id ?? null,
				location: next.location.trim(),
				starts_at: fromZonedInput(next.startDate, next.startTime, zone),
				ends_at: fromZonedInput(next.endDate, next.endTime, zone),
			};
			return event
				? put.mutateAsync({
						id: event.id,
						data: { ...data, updated_at: token },
					})
				: create.mutateAsync({ data });
		},
		[event, put.mutateAsync, create.mutateAsync, choice.idToSend, zone],
	);

	const editor = useContentEditor<EventFields, Event>({
		draftKey: `pranata:draft:agenda:${event?.id ?? "baru"}`,
		item: event,
		fields,
		fieldsOf: (item) => fieldsOf(item, zone),
		apply: (restored) => {
			setTitle(restored.title);
			setLocation(restored.location);
			setStartDate(restored.startDate);
			setStartTime(restored.startTime);
			setEndDate(restored.endDate);
			setEndTime(restored.endTime);
			setBody(restored.body);
			setCategoryId(restored.categoryId);
			setCover(restored.cover);
			setEditorKey((key) => key + 1);
		},
		write,
		fetchLatest: () => getEvent(event?.id ?? ""),
		onSaved: flow.onSaved,
	});

	// Moving the start takes the end along, so an event stays as long as it was
	// instead of ending before it begins.
	function moveStart(date: string, time: string) {
		const shifted = shiftEnd(
			{ date: startDate, time: startTime },
			{ date, time },
			{ date: endDate, time: endTime },
		);
		setStartDate(date);
		setStartTime(time);
		setEndDate(shifted.date);
		setEndTime(shifted.time);
	}

	const errors = editor.fieldErrors;

	return (
		<EditorPage
			heading={event ? (readOnly ? "Agenda" : "Ubah agenda") : "Tambah agenda"}
			saved={event && event.status !== "draft" ? "Tersimpan" : "Draf tersimpan"}
			savedAt={editor.savedAt}
			readOnly={readOnly}
			timeZone={zone}
		>
			{event?.cancelled ? (
				<div className="flex flex-wrap items-center gap-2 text-sm/relaxed">
					<Badge variant="destructive">Dibatalkan</Badge>
					{event.cancellation_note ? (
						<span className="text-muted-foreground">
							{event.cancellation_note}
						</span>
					) : null}
				</div>
			) : null}
			{editor.banner}

			<EditorColumns
				aside={
					<>
						<CategoryCard
							label="Kategori"
							choice={choice}
							onChange={setCategoryId}
							readOnly={readOnly}
							canPublish={canPublish}
							error={errors.category_id}
						/>
						<CoverCard
							cover={cover}
							onChange={setCover}
							readOnly={readOnly}
							error={errors.cover_asset_id}
						/>
					</>
				}
			>
				<Card>
					<CardContent className="flex flex-col gap-4">
						<Field data-invalid={errors.title ? true : undefined}>
							<FieldLabel htmlFor="event-title">Judul</FieldLabel>
							<Input
								id="event-title"
								name="title"
								maxLength={TITLE_MAX}
								autoComplete="off"
								readOnly={readOnly}
								value={title}
								aria-invalid={errors.title ? true : undefined}
								onChange={(e) => setTitle(e.target.value)}
							/>
							{errors.title ? (
								<FieldError role="alert">{errors.title}</FieldError>
							) : null}
						</Field>
						<Field data-invalid={errors.location ? true : undefined}>
							<FieldLabel htmlFor="event-location">Lokasi</FieldLabel>
							<Input
								id="event-location"
								name="location"
								maxLength={LOCATION_MAX}
								autoComplete="off"
								readOnly={readOnly}
								value={location}
								aria-invalid={errors.location ? true : undefined}
								onChange={(e) => setLocation(e.target.value)}
							/>
							{errors.location ? (
								<FieldError role="alert">{errors.location}</FieldError>
							) : null}
						</Field>
						<ClockFields
							label="Mulai"
							idPrefix="event-start"
							abbreviation={abbreviation}
							date={startDate}
							time={startTime}
							onDate={(date) => moveStart(date, startTime)}
							onTime={(time) => moveStart(startDate, time)}
							readOnly={readOnly}
							error={errors.starts_at}
						/>
						<ClockFields
							label="Selesai"
							idPrefix="event-end"
							abbreviation={abbreviation}
							date={endDate}
							time={endTime}
							onDate={setEndDate}
							onTime={setEndTime}
							readOnly={readOnly}
							error={
								errors.ends_at === messageFor("range_invalid")
									? "Waktu selesai harus sesudah waktu mulai."
									: errors.ends_at
							}
						/>
						<div className="flex flex-col gap-2">
							<span className="text-sm/relaxed font-medium">Isi</span>
							<RichTextEditor
								key={editorKey}
								value={body}
								onChange={setBody}
								label="Isi"
								readOnly={readOnly}
							/>
							{errors.body ? (
								<p role="alert" className="text-sm/relaxed text-destructive">
									{errors.body}
								</p>
							) : null}
						</div>
					</CardContent>
				</Card>
			</EditorColumns>

			{editor.dialog}
			{flow.actions.dialog}

			{event ? (
				<PublicationBar
					summary={summaryOf("event", event, editor.token)}
					dirty={editor.dirty}
					onSave={editor.save}
					onChanged={(summary) => flow.changed(summary, editor.adoptToken)}
					onDeleted={() => void navigate({ to: "/admin/situs/agenda" })}
					extras={cancellation}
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

// A date and a time input in the Village's zone, with its abbreviation after.
function ClockFields({
	label,
	idPrefix,
	abbreviation,
	date,
	time,
	onDate,
	onTime,
	readOnly,
	error,
}: Readonly<{
	label: string;
	idPrefix: string;
	abbreviation: string;
	date: string;
	time: string;
	onDate: (date: string) => void;
	onTime: (time: string) => void;
	readOnly: boolean;
	error: string | undefined;
}>) {
	return (
		<Field data-invalid={error ? true : undefined}>
			<FieldLabel htmlFor={`${idPrefix}-date`}>{label}</FieldLabel>
			<div className="flex flex-wrap items-center gap-2">
				<Input
					id={`${idPrefix}-date`}
					type="date"
					className="w-auto"
					readOnly={readOnly}
					value={date}
					aria-invalid={error ? true : undefined}
					onChange={(e) => onDate(e.target.value)}
				/>
				<Input
					id={`${idPrefix}-time`}
					type="time"
					aria-label={`${label} (jam)`}
					className="w-auto"
					readOnly={readOnly}
					value={time}
					aria-invalid={error ? true : undefined}
					onChange={(e) => onTime(e.target.value)}
				/>
				<span className="text-sm/relaxed text-muted-foreground">
					{abbreviation}
				</span>
			</div>
			{error ? <FieldError role="alert">{error}</FieldError> : null}
		</Field>
	);
}
