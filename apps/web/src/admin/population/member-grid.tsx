import { TrashIcon } from "lucide-react";
import {
	type ComponentProps,
	memo,
	type ReactNode,
	useLayoutEffect,
	useState,
} from "react";
import {
	type FieldErrors,
	type MemberDraft,
	type MemberField,
	typedNumber,
} from "@/admin/population/family-draft";
import {
	BornOn,
	RecordedLink,
	recordedAt,
	recordedPast,
} from "@/admin/population/recorded-family";
import { recordedOtherwise } from "@/admin/population/returning";
import {
	type Lookup,
	nameQuery,
	nikQuery,
} from "@/admin/population/use-lookup";
import type {
	LookupMatch,
	PopulationLists,
	ResidentState,
} from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect } from "@/components/ui/native-select";
import { messageFor } from "@/lib/errors";
import { nikMismatch } from "@/lib/nik";
import { parseTypedDate } from "@/lib/typed-date";
import { cn } from "@/lib/utils";

// As the family card names them.
const LABELS: Record<MemberField, string> = {
	name: "Nama",
	nik: "NIK",
	sex: "L/P",
	birth_place: "Tempat lahir",
	birth_date: "Tanggal lahir",
	religion: "Agama",
	education: "Pendidikan",
	occupation: "Pekerjaan",
	marital_status: "Status perkawinan",
	relationship: "Hubungan",
	citizenship: "Kewarganegaraan",
	father_name: "Ayah",
	mother_name: "Ibu",
	reads: "Dapat membaca",
	notes: "Keterangan",
};

type ListField = Extract<MemberField, keyof PopulationLists>;

/**
 * Every list as its `<option>`s, made once because a long form has hundreds,
 * and the words of each value.
 */
export type ListOptions = Record<
	ListField,
	{ options: ReactNode; labels: ReadonlyMap<string, string> }
>;

export function listOptions(lists: PopulationLists): ListOptions {
	const list = (choices: { value: string | number; label: string }[]) => ({
		options: [
			<option key="" value="" />,
			...choices.map(({ value, label }) => (
				<option key={value} value={value}>
					{label}
				</option>
			)),
		],
		labels: new Map(choices.map(({ value, label }) => [String(value), label])),
	});
	return {
		// "L" and "P", as the card has them: the column is as narrow as there.
		sex: list([
			{ value: "male", label: "L" },
			{ value: "female", label: "P" },
		]),
		religion: list(lists.religion),
		education: list(lists.education),
		occupation: list(lists.occupation),
		// Only an import sets "Janda/Duda" (D-74); a row that has it adds it.
		marital_status: list(
			lists.marital_status.filter(({ value }) => value !== "ended"),
		),
		relationship: list(lists.relationship),
		citizenship: list(lists.citizenship),
		reads: list(lists.reads),
	};
}

export interface RowProps {
	member: MemberDraft;
	index: number;
	options: ListOptions;
	errors: FieldErrors;
	found: Lookup["found"];
	// What the Village calls its Hamlets.
	term: string;
	onChange: (index: number, change: Partial<MemberDraft>) => void;
	// The User has left the field, so what stands in it is complete.
	onLeave: (index: number, field: MemberField, member: MemberDraft) => void;
	// Absent for a row that stays.
	onRemove?: (index: number) => void;
	// Only where people arrive, who may have lived here before.
	returns?: Returns;
	// Of someone who is recorded.
	state?: ResidentState;
}

/** Which of the people found by their NIK come back (D-80). */
export interface Returns {
	/** "Ya, orang yang sama" */
	confirm: (member: MemberDraft, resident: string) => void;
	/** The NIKs whose answer waits for what is recorded of them. */
	confirming: readonly string[];
	/** "Bukan orang ini" */
	takeBack: (member: MemberDraft) => void;
}

interface Message {
	field: MemberField;
	text: string;
	// What the API will refuse, against what only needs a second look.
	refused: boolean;
	// The Family it is about.
	match?: LookupMatch;
	// The person belongs in the other Family, so this row may have to go.
	remove?: () => void;
	// Who was found, whom it asks about.
	asks?: string;
	// The person is the one who was found, or was said to be.
	confirm?: () => void;
	confirming?: boolean;
	takeBack?: () => void;
}

// What the API says of a NIK that somebody has, whom the lookup names.
const FOUND = new Set(["nik_taken", "nik_left", "nik_of_dead"]);

// An id has no spaces.
const messageId = (index: number, text: string) =>
	`pesan-${index}-${text.replace(/\W+/g, "-")}`;

// What is to be said about the fields `shown`, the refusals first.
function messagesOf(
	{ member, index, errors, found, term, onRemove, returns, state }: RowProps,
	shown: readonly MemberField[],
): Message[] {
	const messages: Message[] = [];
	const taken = found(nikQuery(member));
	for (const field of shown) {
		const code = errors[`members.${index}.${field}`];
		// The Family that has the NIK says more than that it is taken.
		if (!code || (FOUND.has(code) && taken.length > 0)) continue;
		const text = messageFor(code);
		messages.push({
			field,
			text: text.startsWith(LABELS[field]) ? text : `${LABELS[field]}: ${text}`,
			refused: true,
		});
	}
	if (!shown.includes("nik")) return messages;
	if (state === "died" || state === "left") {
		messages.push({
			field: "name",
			text: `Sudah ${state === "died" ? "meninggal" : "pindah"}. Datanya masih dapat dikoreksi.`,
			refused: false,
		});
	}
	const elsewhere = errors[`members.${index}.id`];
	const remove = onRemove && (() => onRemove(index));
	if (elsewhere) {
		messages.push({
			field: "name",
			text: messageFor(elsewhere),
			refused: true,
			remove,
		});
	}
	for (const match of taken) {
		const past = returns && match.resident?.state !== "active";
		if (past && match.resident) {
			const { id, state } = match.resident;
			if (member.back?.resident === id) {
				messages.push({
					field: "nik",
					text: `Data ${member.back.name} yang dulu dipakai lagi.`,
					refused: false,
					takeBack: () => returns.takeBack(member),
				});
			} else {
				messages.push({
					field: "nik",
					text: recordedPast(match, term),
					refused: true,
					match,
					...(state === "left" && {
						asks: id,
						confirm: () => returns.confirm(member, id),
						confirming: returns.confirming.includes(typedNumber(member.nik)),
					}),
				});
			}
			continue;
		}
		messages.push({
			field: "nik",
			text: `NIK: Sudah ${recordedAt(match, term)}.`,
			refused: true,
			match,
			remove,
		});
	}
	// A Family found by the NIK as well, or for two of its people, is named once.
	const named = new Set(taken.map(({ family }) => family.id));
	for (const match of found(nameQuery(member))) {
		if (named.has(match.family.id)) continue;
		named.add(match.family.id);
		messages.push({
			field: "name",
			text: `Nama dan tanggal lahir yang sama sudah ${recordedAt(match, term)}. Periksa apakah ini orang yang sama.`,
			refused: false,
			match,
		});
	}
	const other = recordedOtherwise(member);
	if (other) messages.push({ ...other, refused: false });
	const differs = nikMismatch(
		typedNumber(member.nik),
		parseTypedDate(member.birth_date),
		member.sex,
	);
	if (differs.birthDate || differs.sex) {
		const what = [
			differs.birthDate ? "tanggal lahir" : null,
			differs.sex ? "L/P" : null,
		].filter(Boolean);
		messages.push({
			field: differs.birthDate ? "birth_date" : "sex",
			text: `Tidak cocok dengan NIK: ${what.join(" dan ")}`,
			refused: false,
		});
	}
	return messages;
}

/** The columns' names, on a screen wide enough to have columns. */
export function GridHead({
	className,
	columns,
}: Readonly<{ className: string; columns: readonly string[] }>) {
	return (
		<div
			aria-hidden="true"
			className={cn(
				"hidden gap-1 rounded-t-xl border-b bg-muted/60 px-2 py-2 text-[0.8125rem] font-medium text-muted-foreground",
				className,
			)}
		>
			{columns.map((column) => (
				<span key={column} className="truncate px-1 first:px-0">
					{column}
				</span>
			))}
		</div>
	);
}

// The two tables of the family card. Below 60rem the columns do not fit, and
// each row becomes a block with its fields two by two, in the same order.
export const PERSON_COLUMNS =
	"@[60rem]:grid @[60rem]:grid-cols-[1.5rem_minmax(8.25rem,1.4fr)_10.25rem_3.5rem_minmax(5.5rem,0.9fr)_7rem_minmax(5.25rem,0.8fr)_minmax(8rem,1.5fr)_minmax(8.5rem,1.6fr)]";
export const FAMILY_COLUMNS =
	"@[60rem]:grid @[60rem]:grid-cols-[1.5rem_minmax(8.5rem,1.5fr)_8.75rem_minmax(9rem,1fr)_8.75rem_minmax(7rem,1.5fr)_minmax(7rem,1.5fr)_2.25rem]";
export const EXTRA_COLUMNS =
	"@[60rem]:grid @[60rem]:grid-cols-[1.5rem_minmax(8.5rem,1fr)_minmax(10rem,1fr)_minmax(0,3fr)]";
export const PERSON_HEADS = [
	"No",
	LABELS.name,
	LABELS.nik,
	LABELS.sex,
	LABELS.birth_place,
	LABELS.birth_date,
	LABELS.religion,
	LABELS.education,
	LABELS.occupation,
];
export const FAMILY_HEADS = [
	"No",
	LABELS.name,
	LABELS.marital_status,
	LABELS.relationship,
	LABELS.citizenship,
	LABELS.father_name,
	LABELS.mother_name,
];
export const EXTRA_HEADS = ["No", LABELS.name, LABELS.reads, LABELS.notes];

function Row({
	columns,
	who,
	messages,
	index,
	children,
}: Readonly<{
	columns: string;
	who: string;
	messages: readonly Message[];
	index: number;
	children: ReactNode;
}>) {
	return (
		<li
			data-recorded-scope={`members.${index}`}
			className="border-b px-3 py-3 last:border-0 @[60rem]:px-2 @[60rem]:py-1.5"
		>
			<fieldset
				aria-label={who}
				className={cn(
					"grid grid-cols-2 items-start gap-3 @[36rem]:grid-cols-4 @[60rem]:gap-1",
					columns,
				)}
			>
				{children}
			</fieldset>
			{/* Always there, so that a warning that comes up is read out. */}
			<div
				role="status"
				className="grid gap-0.5 text-sm not-empty:mt-1.5 @[60rem]:pl-7"
			>
				{messages.map(({ field, text, refused, match, remove, ...past }) => (
					<p
						key={`${field} ${text}`}
						id={messageId(index, text)}
						className={cn(
							"text-warning",
							refused && "text-destructive",
							past.takeBack && "text-muted-foreground",
						)}
					>
						{text}
						{past.asks ? (
							<>
								{" "}
								<BornOn resident={past.asks} />
								Orang yang sama?
							</>
						) : null}
						{match ? (
							<>
								{" "}
								<RecordedLink match={match} />
							</>
						) : null}
						{past.confirm ? (
							<>
								{" "}
								<Button
									type="button"
									variant="outline"
									size="sm"
									disabled={past.confirming}
									onClick={past.confirm}
								>
									{past.confirming
										? "Mengambil datanya…"
										: "Ya, orang yang sama"}
								</Button>
							</>
						) : null}
						{past.takeBack ? (
							<>
								{" "}
								<Button
									type="button"
									variant="outline"
									size="sm"
									onClick={past.takeBack}
								>
									Bukan orang ini
								</Button>
							</>
						) : null}
						{remove ? (
							<>
								{" "}
								<Button
									type="button"
									variant="link"
									tabIndex={-1}
									aria-keyshortcuts="Alt+Delete"
									title="Hapus baris (Alt+Delete)"
									className="h-auto p-0 text-destructive underline"
									onClick={remove}
								>
									Hapus baris ini
								</Button>
							</>
						) : null}
					</p>
				))}
			</div>
		</li>
	);
}

// What every control of a row has in common. `messages` tie it to what is
// said about it.
function control(
	{ member, index, onChange, onLeave }: RowProps,
	field: MemberField,
	messages: readonly Message[],
) {
	const at = `members.${index}.${field}`;
	const own = messages.filter((message) => message.field === field);
	return {
		id: at,
		name: at,
		value: member[field],
		// Or the browser keeps names and numbers for its suggestions.
		autoComplete: "off",
		"aria-invalid": own.some(({ refused }) => refused) || undefined,
		"aria-describedby":
			own.map(({ text }) => messageId(index, text)).join(" ") || undefined,
		onChange: (event: { target: { value: string } }) =>
			onChange(index, { [field]: event.target.value }),
		onBlur: () => onLeave(index, field, member),
	};
}

function Cell({
	field,
	index,
	className,
	children,
}: Readonly<{
	field: MemberField;
	index: number;
	className?: string;
	children: ReactNode;
}>) {
	return (
		<div className={cn("grid min-w-0 gap-1.5", className)}>
			<Label htmlFor={`members.${index}.${field}`} className="@[60rem]:sr-only">
				{LABELS[field]}
				<span className="sr-only"> anggota {index + 1}</span>
			</Label>
			{children}
		</div>
	);
}

// Clear of the bars at the top and the bottom of the window when it is
// scrolled to.
const CONTROL = "scroll-mt-16 scroll-mb-24 @[60rem]:px-2";

let canvas: CanvasRenderingContext2D | null = null;

function widthOf(text: string, font: string): number {
	canvas ??= document.createElement("canvas").getContext("2d");
	if (!canvas) return 0;
	canvas.font = font;
	return canvas.measureText(text).width;
}

// An input tells how long its text is. A list does not, so its text is
// measured, a little too wide rather than too narrow.
function isCut(control: HTMLElement, text: string): boolean {
	if (control instanceof HTMLInputElement) {
		return control.scrollWidth > control.clientWidth;
	}
	const { font, paddingLeft, paddingRight } = getComputedStyle(control);
	const room =
		control.clientWidth -
		Number.parseFloat(paddingLeft) -
		Number.parseFloat(paddingRight);
	return widthOf(text, font) > room;
}

// The whole of a value whose field is too narrow for it, under the field.
// "Karyawan BUMN" and "Karyawan BUMD" would look the same, and a wrong choice
// could not be seen against the card.
function FullText({ of, text }: Readonly<{ of: string; text: string }>) {
	const [cut, setCut] = useState(false);
	useLayoutEffect(() => {
		const control = document.getElementById(of);
		if (!control || !text) {
			setCut(false);
			return;
		}
		const measure = () => setCut(isCut(control, text));
		measure();
		const observer = new ResizeObserver(measure);
		observer.observe(control);
		return () => observer.disconnect();
	}, [of, text]);
	return cut ? (
		<span
			aria-hidden="true"
			className="-mt-0.5 text-xs/snug wrap-anywhere text-muted-foreground @[60rem]:px-1"
		>
			{text}
		</span>
	) : null;
}

function TextCell({
	row,
	field,
	messages,
	className,
	...props
}: Readonly<{
	row: RowProps;
	field: MemberField;
	messages: readonly Message[];
}> &
	ComponentProps<"input">) {
	return (
		<Cell field={field} index={row.index} className={className}>
			<Input
				{...control(row, field, messages)}
				className={CONTROL}
				spellCheck={false}
				{...props}
			/>
			<FullText of={`members.${row.index}.${field}`} text={row.member[field]} />
		</Cell>
	);
}

function ListCell({
	row,
	field,
	messages,
}: Readonly<{
	row: RowProps;
	field: ListField;
	messages: readonly Message[];
}>) {
	const { options, labels } = row.options[field];
	const value = row.member[field];
	// A value the list does not offer, which a row can only keep.
	const kept = value === "ended" ? "Janda/Duda" : null;
	return (
		<Cell field={field} index={row.index}>
			<NativeSelect
				{...control(row, field, messages)}
				className={cn(CONTROL, "@[60rem]:pr-6")}
			>
				{options}
				{kept ? <option value={value}>{kept}</option> : null}
			</NativeSelect>
			<FullText
				of={`members.${row.index}.${field}`}
				text={kept ?? labels.get(value) ?? ""}
			/>
		</Cell>
	);
}

const PERSON_FIELDS: MemberField[] = [
	"name",
	"nik",
	"sex",
	"birth_place",
	"birth_date",
	"religion",
	"education",
	"occupation",
];

/** What a row is called: by its name, or by its place while it has none. */
export function nameOf(member: MemberDraft | undefined, index: number): string {
	return member?.name.trim() || `Anggota ${index + 1}`;
}

/** A row of the card's first table: who somebody is. */
export const PersonRow = memo(function PersonRow(row: RowProps) {
	const { index } = row;
	const messages = messagesOf(row, PERSON_FIELDS);
	const cell = { row, messages };
	return (
		<Row
			columns={PERSON_COLUMNS}
			who={`Anggota ${index + 1}`}
			messages={messages}
			index={index}
		>
			<span className="col-span-full text-sm font-medium @[60rem]:col-span-1 @[60rem]:text-center @[60rem]:leading-9 @[60rem]:font-normal @[60rem]:text-muted-foreground">
				<span className="@[60rem]:hidden">Anggota </span>
				{index + 1}
			</span>
			<TextCell
				{...cell}
				field="name"
				className="col-span-full @[36rem]:col-span-2 @[60rem]:col-span-1"
			/>
			<TextCell
				{...cell}
				field="nik"
				inputMode="numeric"
				className="col-span-full tabular-nums @[36rem]:col-span-2 @[60rem]:col-span-1"
			/>
			<ListCell {...cell} field="sex" />
			<TextCell {...cell} field="birth_place" />
			<TextCell
				{...cell}
				field="birth_date"
				inputMode="numeric"
				placeholder="hh-bb-tttt"
				className="tabular-nums"
			/>
			<ListCell {...cell} field="religion" />
			<ListCell {...cell} field="education" />
			<ListCell {...cell} field="occupation" />
		</Row>
	);
});

const FAMILY_FIELDS: MemberField[] = [
	"marital_status",
	"relationship",
	"citizenship",
	"father_name",
	"mother_name",
];

/** A row of the card's second table: whose somebody is. */
export const FamilyRow = memo(function FamilyRow(row: RowProps) {
	const { member, index, onRemove } = row;
	const messages = messagesOf(row, FAMILY_FIELDS);
	const cell = { row, messages };
	return (
		<Row
			columns={FAMILY_COLUMNS}
			who={`Status dan orang tua anggota ${index + 1}`}
			messages={messages}
			index={index}
		>
			<span className="hidden text-center text-sm leading-9 text-muted-foreground @[60rem]:block">
				{index + 1}
			</span>
			<span
				className={cn(
					"self-center text-sm font-medium wrap-anywhere @[60rem]:col-span-1 @[60rem]:px-1",
					// Beside its button, or alone on the line.
					onRemove ? "@[36rem]:col-span-3" : "col-span-full",
				)}
			>
				{nameOf(member, index)}
			</span>
			{onRemove ? (
				// Not a stop between two fields: Alt+Delete does it from any
				// field of the row.
				<Button
					type="button"
					variant="ghost"
					size="icon"
					tabIndex={-1}
					aria-label={`Hapus ${nameOf(member, index)}`}
					aria-keyshortcuts="Alt+Delete"
					title="Hapus baris (Alt+Delete)"
					className="justify-self-end @[60rem]:order-last @[60rem]:text-muted-foreground"
					onClick={() => onRemove(index)}
				>
					<TrashIcon aria-hidden="true" />
				</Button>
			) : null}
			<ListCell {...cell} field="marital_status" />
			<ListCell {...cell} field="relationship" />
			<ListCell {...cell} field="citizenship" />
			<TextCell {...cell} field="father_name" />
			<TextCell {...cell} field="mother_name" />
		</Row>
	);
});

const EXTRA_FIELDS: MemberField[] = ["reads", "notes"];

/** What the family card does not have. */
export const ExtraRow = memo(function ExtraRow(row: RowProps) {
	const { member, index } = row;
	const messages = messagesOf(row, EXTRA_FIELDS);
	const cell = { row, messages };
	return (
		<Row
			columns={EXTRA_COLUMNS}
			who={`Isian lain anggota ${index + 1}`}
			messages={messages}
			index={index}
		>
			<span className="hidden text-center text-sm leading-9 text-muted-foreground @[60rem]:block">
				{index + 1}
			</span>
			<span className="col-span-full self-center text-sm font-medium wrap-anywhere @[60rem]:col-span-1 @[60rem]:px-1">
				{nameOf(member, index)}
			</span>
			<ListCell {...cell} field="reads" />
			<TextCell
				{...cell}
				field="notes"
				className="col-span-full @[36rem]:col-span-3 @[60rem]:col-span-1"
			/>
		</Row>
	);
});
