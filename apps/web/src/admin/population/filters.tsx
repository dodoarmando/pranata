import type { UseQueryResult } from "@tanstack/react-query";
import { ListFilterIcon } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { byHamlet, useHamletTerm } from "@/admin/population/place-picker";
import {
	filterCount,
	type SearchStore,
	useSearch,
} from "@/admin/population/search-store";
import type {
	FamilyFilter,
	NikState,
	PopulationLists,
	ResidentFilter,
	ResidentState,
} from "@/api/generated/model";
import { useGetPopulationProgress } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel, FieldTitle } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect } from "@/components/ui/native-select";
import { formatCount } from "@/lib/format-count";
import { hamletLabel, rtLabel, unitNumber } from "@/lib/region-labels";

// As long as a name may be.
const TEXT_MAX = 100;

// As the empty box says, on a phone too.
const LABEL = "Cari nama, NIK, nomor KK";

/**
 * The search box of a list, with the filters behind "Saring".
 * `children` are the filters' fields.
 */
export function SearchBar<Filter>({
	store,
	found,
	noun,
	label = LABEL,
	children,
}: Readonly<{
	store: SearchStore<Filter>;
	// What the list below shows.
	found: UseQueryResult<{ total: number }>;
	// "orang"
	noun: string;
	/** What it finds by. */
	label?: string;
	children: ReactNode;
}>) {
	const { text, filter } = useSearch(store);
	const [open, setOpen] = useState(false);
	const panel = useId();
	const box = useRef<HTMLInputElement>(null);
	const toggle = useRef<HTMLButtonElement>(null);
	const count = filterCount(filter);

	// Whoever opens the screen is about to type. Whoever comes back to their
	// results is not, and stays where they were.
	useEffect(() => {
		if (!store.current().text) box.current?.focus({ preventScroll: true });
	}, [store]);

	return (
		<div className="grid gap-3">
			<div className="flex flex-wrap items-center gap-2">
				<Input
					ref={box}
					type="search"
					aria-label={label}
					placeholder={label}
					autoComplete="off"
					spellCheck={false}
					enterKeyHint="search"
					maxLength={TEXT_MAX}
					className="min-w-48 flex-1 md:max-w-md"
					value={text}
					onChange={(event) => store.type(event.target.value)}
				/>
				<Button
					ref={toggle}
					type="button"
					variant="outline"
					aria-expanded={open}
					aria-controls={panel}
					onClick={() => setOpen(!open)}
				>
					<ListFilterIcon data-icon="inline-start" />
					{count > 0 ? `Saring (${count})` : "Saring"}
				</Button>
				{count > 0 ? (
					<Button type="button" variant="ghost" onClick={store.clear}>
						Hapus saringan
					</Button>
				) : null}
			</div>
			<div
				id={panel}
				hidden={!open}
				className="grid gap-x-4 gap-y-3 rounded-lg border bg-card p-4 sm:grid-cols-2 lg:grid-cols-4 [&[hidden]]:hidden"
			>
				{open ? (
					<>
						{children}
						{/* The filters are longer than a phone's screen. */}
						<Button
							type="button"
							className="col-span-full lg:hidden"
							onClick={() => {
								setOpen(false);
								// It stands right above the list.
								toggle.current?.focus();
							}}
						>
							{found.data && !found.isPlaceholderData
								? `Lihat ${formatCount(found.data.total)} ${noun}`
								: "Lihat hasil"}
						</Button>
					</>
				) : null}
			</div>
		</div>
	);
}

type Option = { value: string | number; label: string };

// A list to choose one value from, or `none` of them.
export function Choice({
	label,
	none = "Semua",
	value,
	options,
	onChange,
}: Readonly<{
	label: string;
	none?: string;
	value: string | number | null | undefined;
	options: readonly Option[];
	onChange: (value: string | undefined) => void;
}>) {
	const id = useId();
	return (
		<Field>
			<FieldLabel htmlFor={id}>{label}</FieldLabel>
			<NativeSelect
				id={id}
				value={value ?? ""}
				onChange={(event) => onChange(event.target.value || undefined)}
			>
				<option value="">{none}</option>
				{options.map((option) => (
					<option key={option.value} value={option.value}>
						{option.label}
					</option>
				))}
			</NativeSelect>
		</Field>
	);
}

type PlaceFilter = Pick<FamilyFilter, "hamlet_id" | "rw_id" | "rt_id">;

// The Hamlet, the RW and the RT, each narrowing what the next one offers.
function PlaceChoices({
	filter,
	onChange,
}: Readonly<{
	filter: PlaceFilter;
	onChange: (choices: PlaceFilter) => void;
}>) {
	const term = useHamletTerm();
	const rts = useGetPopulationProgress().data?.rts ?? [];
	const inHamlet = rts.filter(
		({ place }) => !filter.hamlet_id || place.hamlet_id === filter.hamlet_id,
	);
	const inRw = inHamlet.filter(
		({ place }) => !filter.rw_id || place.rw_id === filter.rw_id,
	);
	const rws = new Map(
		inHamlet.flatMap(({ place }) =>
			place.rw_id && place.rw ? [[place.rw_id, place.rw] as const] : [],
		),
	);
	return (
		<>
			<Choice
				label={term}
				value={filter.hamlet_id}
				options={byHamlet(rts).map(({ id, name }) => ({
					value: id,
					label: hamletLabel(term, name),
				}))}
				onChange={(hamlet_id) =>
					onChange({ hamlet_id, rw_id: undefined, rt_id: undefined })
				}
			/>
			{/* A Village may have no RWs. */}
			{rws.size > 0 ? (
				<Choice
					label="RW"
					value={filter.rw_id}
					options={[...rws].map(([value, rw]) => ({
						value,
						label: `RW ${unitNumber(rw)}`,
					}))}
					onChange={(rw_id) => onChange({ rw_id, rt_id: undefined })}
				/>
			) : null}
			<Choice
				label="RT"
				value={filter.rt_id}
				options={inRw.map(({ place }) => ({
					value: place.rt_id,
					label: rtLabel(place, term),
				}))}
				onChange={(rt_id) => onChange({ rt_id })}
			/>
		</>
	);
}

const NIK_STATES: { value: NikState; label: string }[] = [
	{ value: "missing", label: "Belum diisi" },
	{ value: "mismatch", label: "Tidak cocok dengan data" },
];

const STATES: { value: ResidentState; label: string }[] = [
	{ value: "died", label: "Meninggal" },
	{ value: "left", label: "Pindah" },
];

function AgeInput({
	label,
	value,
	onChange,
}: Readonly<{
	label: string;
	value: number | null | undefined;
	onChange: (age: number | undefined) => void;
}>) {
	return (
		<Input
			inputMode="numeric"
			autoComplete="off"
			maxLength={3}
			aria-label={label}
			value={value ?? ""}
			onChange={(event) => {
				const digits = event.target.value.replace(/\D/g, "");
				onChange(digits ? Number(digits) : undefined);
			}}
		/>
	);
}

/** Everything a Resident can be found by besides the text (D-75). */
export function PeopleFilters({
	store,
	lists,
}: Readonly<{ store: SearchStore<ResidentFilter>; lists: PopulationLists }>) {
	const { filter } = useSearch(store);
	return (
		<>
			<PlaceChoices filter={filter} onChange={store.choose} />
			<Choice
				label="Jenis kelamin"
				value={filter.sex}
				options={lists.sex}
				onChange={(sex) => store.choose({ sex: sex as ResidentFilter["sex"] })}
			/>
			<Field>
				<FieldTitle>Umur (tahun)</FieldTitle>
				<div className="flex items-center gap-2">
					<AgeInput
						label="Umur dari"
						value={filter.age_from}
						onChange={(age_from) => store.choose({ age_from }, true)}
					/>
					<span aria-hidden="true">–</span>
					<AgeInput
						label="Umur sampai"
						value={filter.age_to}
						onChange={(age_to) => store.choose({ age_to }, true)}
					/>
				</div>
			</Field>
			<Choice
				label="Hubungan"
				value={filter.relationship}
				options={lists.relationship}
				onChange={(relationship) =>
					store.choose({
						relationship: relationship as ResidentFilter["relationship"],
					})
				}
			/>
			<Choice
				label="Agama"
				value={filter.religion}
				options={lists.religion}
				onChange={(religion) =>
					store.choose({ religion: religion as ResidentFilter["religion"] })
				}
			/>
			<Choice
				label="Pendidikan"
				value={filter.education}
				options={lists.education}
				onChange={(education) =>
					store.choose({ education: education as ResidentFilter["education"] })
				}
			/>
			<Choice
				label="Pekerjaan"
				value={filter.occupation}
				options={lists.occupation}
				onChange={(code) =>
					store.choose({ occupation: code ? Number(code) : undefined })
				}
			/>
			<Choice
				label="Status perkawinan"
				value={filter.marital_status}
				options={lists.marital_status}
				onChange={(status) =>
					store.choose({
						marital_status: status as ResidentFilter["marital_status"],
					})
				}
			/>
			<Choice
				label="Kewarganegaraan"
				value={filter.citizenship}
				options={lists.citizenship}
				onChange={(citizenship) =>
					store.choose({
						citizenship: citizenship as ResidentFilter["citizenship"],
					})
				}
			/>
			<Choice
				label="NIK"
				value={filter.nik}
				options={NIK_STATES}
				onChange={(nik) => store.choose({ nik: nik as ResidentFilter["nik"] })}
			/>
			<Choice
				label="Keadaan"
				none="Tinggal di desa"
				value={filter.state}
				options={STATES}
				onChange={(state) =>
					store.choose({ state: state as ResidentFilter["state"] })
				}
			/>
		</>
	);
}

/** Where a Family lives, and what about it still needs work. */
export function FamilyFilters({
	store,
}: Readonly<{ store: SearchStore<FamilyFilter> }>) {
	const { filter } = useSearch(store);
	return (
		<>
			<PlaceChoices filter={filter} onChange={store.choose} />
			<div className="grid content-end gap-2.5 sm:max-lg:col-span-2">
				<Label className="gap-2.5">
					<Checkbox
						checked={filter.card_number_missing ?? false}
						onCheckedChange={(on) =>
							store.choose({ card_number_missing: on || undefined })
						}
					/>
					Nomor KK belum diisi
				</Label>
				<Label className="gap-2.5">
					<Checkbox
						checked={filter.changed_since_check ?? false}
						onCheckedChange={(on) =>
							store.choose({ changed_since_check: on || undefined })
						}
					/>
					Berubah sejak diperiksa
				</Label>
			</div>
		</>
	);
}
