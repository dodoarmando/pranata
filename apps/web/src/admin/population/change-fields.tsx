import type { ComponentProps, ReactNode } from "react";
import { countedLater, dateProblem } from "@/admin/population/event-draft";
import { useToday } from "@/admin/population/facts";
import type { ChangeFormState } from "@/admin/population/use-change-form";
import {
	useGetPopulationStatus,
	useListMonths,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
	Field,
	FieldDescription,
	FieldError,
	FieldLabel,
} from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect } from "@/components/ui/native-select";
import { Textarea } from "@/components/ui/textarea";
import { messageFor } from "@/lib/errors";
import { formatTypedDate, parseTypedDate } from "@/lib/typed-date";

// The fields of the forms of dated changes. `name` is what the API calls each.

const NOTE_MAX = 500;

interface Labelled {
	name: string;
	label: string;
	/** The code of what is wrong with it. */
	error?: string;
	help?: ReactNode;
}

function LabelledField({
	name,
	label,
	error,
	help,
	children,
}: Readonly<Labelled & { children: ReactNode }>) {
	return (
		<Field data-invalid={error ? true : undefined}>
			<FieldLabel htmlFor={name}>{label}</FieldLabel>
			{children}
			{error ? (
				<FieldError id={`${name}-pesan`}>{messageFor(error)}</FieldError>
			) : null}
			{help ? (
				<FieldDescription id={`${name}-bantuan`}>{help}</FieldDescription>
			) : null}
		</Field>
	);
}

const described = ({ name, error, help }: Omit<Labelled, "label">) => ({
	id: name,
	name,
	autoComplete: "off",
	"aria-invalid": error ? true : undefined,
	"aria-describedby":
		[error && `${name}-pesan`, help && `${name}-bantuan`]
			.filter(Boolean)
			.join(" ") || undefined,
});

export function TextField({
	name,
	label,
	error,
	help,
	onChange,
	...props
}: Readonly<Labelled & { value: string; onChange: (text: string) => void }> &
	Omit<ComponentProps<typeof Input>, "name" | "value" | "onChange">) {
	return (
		<LabelledField name={name} label={label} error={error} help={help}>
			<Input
				{...described({ name, error, help })}
				spellCheck={false}
				onChange={(event) => onChange(event.target.value)}
				{...props}
			/>
		</LabelledField>
	);
}

/** For a few sentences, where nobody's number belongs. */
export function NoteField({
	name,
	label,
	error,
	help = "Jangan tulis NIK atau nomor KK di sini.",
	value,
	onChange,
}: Readonly<Labelled & { value: string; onChange: (text: string) => void }>) {
	return (
		<LabelledField name={name} label={label} error={error} help={help}>
			<Textarea
				{...described({ name, error, help })}
				maxLength={NOTE_MAX}
				value={value}
				onChange={(event) => onChange(event.target.value)}
			/>
		</LabelledField>
	);
}

export function ListField({
	name,
	label,
	error,
	help,
	value,
	none,
	options,
	onChange,
}: Readonly<
	Labelled & {
		value: string;
		/** Stands for "", when nothing is chosen yet. */
		none?: string;
		options: readonly { value: string; label: string }[];
		onChange: (value: string) => void;
	}
>) {
	return (
		<LabelledField name={name} label={label} error={error} help={help}>
			<NativeSelect
				{...described({ name, error, help })}
				value={value}
				onChange={(event) => onChange(event.target.value)}
			>
				{none ? <option value="">{none}</option> : null}
				{options.map((option) => (
					<option key={option.value} value={option.value}>
						{option.label}
					</option>
				))}
			</NativeSelect>
		</LabelledField>
	);
}

const DATE = "header.happened_on";

/**
 * The date of a change, and in which month it counts when that is not its own
 * (D-81).
 */
export function ChangeDate({
	of,
	label,
	what,
}: Readonly<{
	of: ChangeFormState;
	label: string;
	what?: "Peristiwa" | "Perubahan";
}>) {
	const today = useToday();
	const { header, setHeader, errors, setError } = of;
	return (
		<div className="grid content-start gap-2">
			<TextField
				name={DATE}
				label={label}
				error={errors[DATE]}
				inputMode="numeric"
				placeholder="hh-bb-tttt"
				className="tabular-nums sm:w-40"
				value={header.date}
				onChange={(date) => {
					setHeader({ date });
					setError(DATE, null);
				}}
				onBlur={() => {
					if (!header.date.trim()) return;
					const day = parseTypedDate(header.date);
					if (day) setHeader({ date: formatTypedDate(day) });
					setError(DATE, dateProblem(header.date, today));
				}}
			/>
			<CountedMonth
				day={
					dateProblem(header.date, today) ? null : parseTypedDate(header.date)
				}
				what={what}
			/>
		</div>
	);
}

function CountedMonth({
	day,
	what,
}: Readonly<{ day: string | null; what?: "Peristiwa" | "Perubahan" }>) {
	const months = useListMonths();
	const status = useGetPopulationStatus();
	const first = status.data?.first_month;
	const counted =
		day && months.data && first
			? countedLater(day, months.data, first, what)
			: null;
	return (
		<>
			{/* Always there, so that what comes up is read out. */}
			<p role="status" className="text-sm/relaxed text-warning empty:hidden">
				{counted}
			</p>
			{day && !months.data && months.isError ? (
				<div className="flex flex-wrap items-center gap-2 text-sm/relaxed">
					<span className="text-destructive">
						Bulan rekapnya belum dapat dipastikan.
					</span>
					<Button
						type="button"
						variant="outline"
						size="sm"
						onClick={() => void months.refetch()}
					>
						Coba lagi
					</Button>
				</div>
			) : null}
		</>
	);
}

/** Where someone died, came from or went to. */
export function OutsidePlace(
	props: Readonly<
		Pick<Labelled, "name" | "label" | "error"> & {
			value: string;
			onChange: (text: string) => void;
		}
	>,
) {
	return (
		<TextField
			{...props}
			help="Tempat ini ikut tercetak di data pribadi warga. Jangan tulis nama orang lain di sini."
		/>
	);
}

/** Marks what puts the records right and did not happen on that day (D-80). */
export function CorrectionField({
	of: { header, setHeader },
	children,
}: Readonly<{ of: ChangeFormState; children: string }>) {
	const help = "header.record_correction-bantuan";
	return (
		<div className="grid gap-1">
			<Label className="gap-2.5">
				<Checkbox
					checked={header.correction}
					aria-describedby={help}
					onCheckedChange={(correction) => setHeader({ correction })}
				/>
				Koreksi pencatatan
			</Label>
			<p id={help} className="text-sm/relaxed text-muted-foreground">
				{children}
			</p>
		</div>
	);
}
