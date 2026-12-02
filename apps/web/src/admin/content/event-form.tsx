import { useNavigate, useRouteContext } from "@tanstack/react-router";
import { useCallback, useMemo, useState } from "react";
import {
	CategoryListDialog,
	NEWS_CATEGORY_HOOKS,
} from "@/admin/content/category-list-dialog";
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
import { useEventCancel } from "@/admin/content/use-event-cancel";
import { useVillageTimeZone } from "@/admin/content/use-time-zone";
import { ApiError } from "@/api/fetcher";
import { useListCategories } from "@/api/generated/categories/categories";
import {
	getEvent,
	getGetEventQueryKey,
	useCreateEvent,
	usePutEvent,
} from "@/api/generated/events/events";
import type { Event, MediaRef } from "@/api/generated/model";
import { ImageUpload } from "@/components/image-upload";
import { RichTextEditor } from "@/components/rich-text-editor";
import { Badge } from "@/components/ui/badge";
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
import { Skeleton } from "@/components/ui/skeleton";
import { pickVariant } from "@/lib/media";
import { can } from "@/lib/permissions";
import { asDoc, type RichTextDoc, sanitizeDoc } from "@/lib/rich-text";
import {
	fromZonedInput,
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
			<div className="mx-auto flex max-w-5xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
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
	const categories = useListCategories();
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

	// The built-in "Umum" stands in until a category is picked, and for one
	// that was deleted meanwhile.
	const list = categories.data ?? [];
	const selected =
		list.find((category) => category.id === categoryId) ??
		list.find((category) => category.is_builtin);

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
				category_id: next.categoryId && selected ? selected.id : null,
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
		[event, put.mutateAsync, create.mutateAsync, selected, zone],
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

	const coverVariant = cover ? pickVariant(cover.variants) : undefined;
	const errors = editor.fieldErrors;

	return (
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<EditorHeading
				heading={
					event ? (readOnly ? "Agenda" : "Ubah agenda") : "Tambah agenda"
				}
				saved={
					event && event.status !== "draft" ? "Tersimpan" : "Draf tersimpan"
				}
				savedAt={editor.savedAt}
				readOnly={readOnly}
				timeZone={zone}
			/>
			{event?.cancelled ? (
				<div className="flex flex-wrap items-center gap-2 text-sm">
					<Badge variant="destructive">Dibatalkan</Badge>
					{event.cancellation_note ? (
						<span className="text-muted-foreground">
							{event.cancellation_note}
						</span>
					) : null}
				</div>
			) : null}
			{editor.banner}

			<div className="grid items-start gap-4 md:grid-cols-[1fr_20rem]">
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
							onDate={setStartDate}
							onTime={setStartTime}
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
							error={errors.ends_at}
						/>
						<div className="flex flex-col gap-2">
							<span className="text-sm font-medium">Isi</span>
							<RichTextEditor
								key={editorKey}
								value={body}
								onChange={setBody}
								label="Isi"
								readOnly={readOnly}
							/>
							{errors.body ? (
								<p role="alert" className="text-sm text-destructive">
									{errors.body}
								</p>
							) : null}
						</div>
					</CardContent>
				</Card>

				<div className="flex flex-col gap-4">
					<Card>
						<CardHeader>
							<CardTitle>Kategori</CardTitle>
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
								<SelectTrigger aria-label="Kategori" className="w-full">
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
							{errors.category_id ? (
								<p role="alert" className="text-sm text-destructive">
									{errors.category_id}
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
							{errors.cover_asset_id ? (
								<p role="alert" className="text-sm text-destructive">
									{errors.cover_asset_id}
								</p>
							) : null}
						</CardContent>
					</Card>
				</div>
			</div>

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
		</div>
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
				<span className="text-sm text-muted-foreground">{abbreviation}</span>
			</div>
			{error ? <FieldError role="alert">{error}</FieldError> : null}
		</Field>
	);
}
