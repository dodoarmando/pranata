import { TrashIcon } from "lucide-react";
import { type ComponentProps, memo, type ReactNode } from "react";
import {
	type FieldErrors,
	type MemberDraft,
	typedNumber,
} from "@/admin/population/family-draft";
import {
	type Lookup,
	nameQuery,
	nikQuery,
} from "@/admin/population/use-lookup";
import type { LookupMatch, PopulationLists } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect } from "@/components/ui/native-select";
import { messageFor } from "@/lib/errors";
import { nikMismatch } from "@/lib/nik";
import { rtLabel } from "@/lib/region-labels";
import { parseTypedDate } from "@/lib/typed-date";
import { cn } from "@/lib/utils";

type Field = Exclude<keyof MemberDraft, "id" | "key" | "from_nik">;

// As the family card names them.
const LABELS: Record<Field, string> = {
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

type ListField = Extract<Field, keyof PopulationLists>;

/** The `<option>`s of every list, made once: a long form has hundreds. */
export type ListOptions = Record<ListField, ReactNode>;

export function listOptions(lists: PopulationLists): ListOptions {
	const options = (choices: { value: string | number; label: string }[]) => [
		<option key="" value="" />,
		...choices.map(({ value, label }) => (
			<option key={value} value={value}>
				{label}
			</option>
		)),
	];
	return {
		// "L" and "P", as the card has them: the column is as narrow as there.
		sex: options([
			{ value: "male", label: "L" },
			{ value: "female", label: "P" },
		]),
		religion: options(lists.religion),
		education: options(lists.education),
		occupation: options(lists.occupation),
		// Only an import sets "Janda/Duda" (D-74); a row that has it adds it.
		marital_status: options(
			lists.marital_status.filter(({ value }) => value !== "ended"),
		),
		relationship: options(lists.relationship),
		citizenship: options(lists.citizenship),
		reads: options(lists.reads),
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
	onLeave: (index: number, field: Field, member: MemberDraft) => void;
	// Absent for the only row.
	onRemove?: (index: number) => void;
}

interface Message {
	field: Field;
	text: string;
	// What the API will refuse, against what only needs a second look.
	refused: boolean;
}

/** "Sudah tercatat di keluarga Sutrisno, RT 003 RW 001" */
export function recordedAt({ family }: LookupMatch, term: string): string {
	const whose = family.head_name
		? `keluarga ${family.head_name}`
		: "keluarga tanpa kepala";
	return `tercatat di ${whose}, ${rtLabel(family.place, term)}`;
}

// An id has no spaces.
const messageId = (index: number, text: string) =>
	`pesan-${index}-${text.replace(/\W+/g, "-")}`;

// What is to be said about the fields `shown`, the refusals first.
function messagesOf(
	{ member, index, errors, found, term }: RowProps,
	shown: readonly Field[],
): Message[] {
	const messages: Message[] = [];
	const taken = found(nikQuery(member));
	for (const field of shown) {
		const code = errors[`members.${index}.${field}`];
		// The Family that has the NIK says more than that it is taken.
		if (!code || (code === "nik_taken" && taken.length > 0)) continue;
		const text = messageFor(code);
		messages.push({
			field,
			text: text.startsWith(LABELS[field]) ? text : `${LABELS[field]}: ${text}`,
			refused: true,
		});
	}
	if (!shown.includes("nik")) return messages;
	for (const match of taken) {
		messages.push({
			field: "nik",
			text: `NIK: Sudah ${recordedAt(match, term)}`,
			refused: true,
		});
	}
	for (const match of found(nameQuery(member))) {
		// Found by the NIK as well: it is one person, named once.
		if (taken.some(({ family }) => family.id === match.family.id)) continue;
		messages.push({
			field: "name",
			text: `Nama dan tanggal lahir yang sama sudah ${recordedAt(match, term)}. Periksa apakah ini orang yang sama.`,
			refused: false,
		});
	}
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
	"@[60rem]:grid @[60rem]:grid-cols-[1.5rem_minmax(8.5rem,1.5fr)_10.25rem_3.5rem_minmax(6rem,1fr)_7rem_minmax(5.5rem,0.8fr)_minmax(7rem,1.1fr)_minmax(7rem,1.1fr)]";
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
		<li className="border-b px-3 py-3 last:border-0 @[60rem]:px-2 @[60rem]:py-1.5">
			<fieldset
				aria-label={who}
				className={cn(
					"grid grid-cols-2 items-end gap-3 @[36rem]:grid-cols-4 @[60rem]:items-center @[60rem]:gap-1",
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
				{messages.map(({ field, text, refused }) => (
					<p
						key={`${field} ${text}`}
						id={messageId(index, text)}
						className={refused ? "text-destructive" : "text-warning"}
					>
						{text}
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
	field: Field,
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
	field: Field;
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

function TextCell({
	row,
	field,
	messages,
	className,
	...props
}: Readonly<{
	row: RowProps;
	field: Field;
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
		</Cell>
	);
}

function ListCell({
	row,
	field,
	messages,
	children,
}: Readonly<{
	row: RowProps;
	field: ListField;
	messages: readonly Message[];
	children?: ReactNode;
}>) {
	return (
		<Cell field={field} index={row.index}>
			<NativeSelect
				{...control(row, field, messages)}
				className={cn(CONTROL, "@[60rem]:pr-6")}
			>
				{row.options[field]}
				{children}
			</NativeSelect>
		</Cell>
	);
}

const PERSON_FIELDS: Field[] = [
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
			<span className="col-span-full text-sm font-medium @[60rem]:col-span-1 @[60rem]:text-center @[60rem]:font-normal @[60rem]:text-muted-foreground">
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

const FAMILY_FIELDS: Field[] = [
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
			<span className="hidden text-center text-sm text-muted-foreground @[60rem]:block">
				{index + 1}
			</span>
			<span
				className={cn(
					"truncate text-sm font-medium @[60rem]:col-span-1 @[60rem]:px-1",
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
			<ListCell {...cell} field="marital_status">
				{member.marital_status === "ended" ? (
					<option value="ended">Janda/Duda</option>
				) : null}
			</ListCell>
			<ListCell {...cell} field="relationship" />
			<ListCell {...cell} field="citizenship" />
			<TextCell {...cell} field="father_name" />
			<TextCell {...cell} field="mother_name" />
		</Row>
	);
});

const EXTRA_FIELDS: Field[] = ["reads", "notes"];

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
			<span className="hidden text-center text-sm text-muted-foreground @[60rem]:block">
				{index + 1}
			</span>
			<span className="col-span-full truncate text-sm font-medium @[60rem]:col-span-1 @[60rem]:px-1">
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
