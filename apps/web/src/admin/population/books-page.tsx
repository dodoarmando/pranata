import type { UseQueryResult } from "@tanstack/react-query";
import { Link, useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useId, useState } from "react";
import { actionMessage } from "@/admin/government/error-message";
import { useToday } from "@/admin/population/facts";
import { MonthPrint } from "@/admin/population/month-print";
import { monthName, monthStatus } from "@/admin/population/months";
import {
	byHamlet,
	PlacePicker,
	useHamletTerm,
} from "@/admin/population/place-picker";
import { PrintButton } from "@/admin/population/print-dialog";
import { useSudo } from "@/admin/sudo";
import type {
	MonthLine,
	RegisterScope,
	RtProgress,
	SignedPaper,
} from "@/api/generated/model";
import {
	printCheckList,
	printMutations,
	printRecap,
	printResidentRegister,
	printStayRegister,
	useGetPopulationProgress,
	useListMonths,
} from "@/api/generated/population/population";
import { Button, ButtonLink } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect } from "@/components/ui/native-select";
import { Skeleton } from "@/components/ui/skeleton";
import { can } from "@/lib/permissions";
import { hamletLabel, rtLabel } from "@/lib/region-labels";

const NUMBERS = "Berisi NIK dan nomor KK lengkap. Simpan baik-baik.";

/**
 * Every book of the regulation and every list in one place, each only for whom
 * may print it (D-62, D-88).
 */
export function BooksPage() {
	const { session } = useRouteContext({ from: "/admin" });
	const seesNumbers = can(session, "resident.sensitive");
	return (
		<>
			<Shelf title="Buku administrasi penduduk">
				{seesNumbers ? (
					<Row
						title="Buku induk penduduk"
						description="Semua warga yang tinggal di desa, keluarga demi keluarga."
					>
						<ResidentRegister />
					</Row>
				) : null}
				<Row
					title="Buku mutasi penduduk"
					description="Kelahiran, kematian, kedatangan, dan kepindahan dalam satu bulan."
				>
					<OfAMonth label="Cetak buku mutasi" print={printMutations} />
				</Row>
				<Row
					title="Buku rekapitulasi jumlah penduduk"
					description="Jumlah penduduk pada awal dan akhir bulan, dan apa yang mengubahnya."
				>
					<OfAMonth label="Cetak buku rekapitulasi" print={printRecap} />
				</Row>
				{seesNumbers ? (
					<Row
						title="Buku penduduk sementara"
						description="Orang yang tinggal sementara di desa, menurut tahun datangnya."
					>
						<StayRegister />
					</Row>
				) : null}
			</Shelf>
			<Shelf title="Daftar">
				<Row
					title="Daftar periksa RT"
					description="Keluarga di satu RT, untuk diperiksa ketua RT. Tanpa NIK dan nomor KK."
				>
					<CheckList />
				</Row>
				<Row
					title="Daftar penduduk"
					description="Cari atau saring dulu di Penduduk, lalu tekan Cetak daftar di sana."
				>
					<ButtonLink
						variant="outline"
						render={<Link to="/admin/kependudukan/penduduk" />}
					>
						Buka Penduduk
					</ButtonLink>
				</Row>
			</Shelf>
		</>
	);
}

function Shelf({
	title,
	children,
}: Readonly<{ title: string; children: ReactNode }>) {
	const id = useId();
	return (
		<section aria-labelledby={id} className="grid gap-3">
			<h2 id={id} className="text-base font-semibold">
				{title}
			</h2>
			<ul className="divide-y rounded-lg border bg-card text-sm/relaxed">
				{children}
			</ul>
		</section>
	);
}

function Row({
	title,
	description,
	children,
}: Readonly<{ title: string; description: string; children: ReactNode }>) {
	return (
		<li className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 p-4">
			<div className="min-w-0">
				<h3 className="font-medium">{title}</h3>
				<p className="max-w-prose text-muted-foreground">{description}</p>
			</div>
			{children}
		</li>
	);
}

/** What a book needs to know before it can be asked for. */
function WhenLoaded<Data>({
	query,
	what,
	children,
}: Readonly<{
	query: UseQueryResult<Data>;
	/** "Daftar bulan" */
	what: string;
	children: (data: Data) => ReactNode;
}>) {
	if (query.data !== undefined) return children(query.data);
	if (!query.isError || query.isFetching)
		return <Skeleton className="h-9 w-44" />;
	return (
		<div role="alert" className="flex flex-wrap items-center gap-3">
			<span className="text-destructive">
				{what} gagal dimuat. {actionMessage(query.error)}
			</span>
			<Button
				type="button"
				variant="outline"
				size="sm"
				onClick={() => void query.refetch()}
			>
				Coba lagi
			</Button>
		</div>
	);
}

const VILLAGE = "village";

/** The whole Village, or as "hamlet:<id>" or "rt:<id>" a part of it. */
function scopeOf(value: string): RegisterScope {
	const [kind, id = ""] = value.split(":");
	return kind === "hamlet" || kind === "rt" ? { kind, id } : { kind: VILLAGE };
}

function ScopePicker({
	id,
	rts,
	value,
	disabled,
	onChange,
}: Readonly<{
	id: string;
	rts: readonly RtProgress[];
	value: string;
	disabled: boolean;
	onChange: (value: string) => void;
}>) {
	const term = useHamletTerm();
	return (
		<NativeSelect
			id={id}
			value={value}
			disabled={disabled}
			onChange={(event) => onChange(event.target.value)}
		>
			<option value={VILLAGE}>Seluruh desa</option>
			{byHamlet(rts).map((hamlet) => {
				const name = hamletLabel(term, hamlet.name);
				return (
					<optgroup key={hamlet.id} label={name}>
						<option value={`hamlet:${hamlet.id}`}>Seluruh {name}</option>
						{hamlet.rows.map(({ place }) => (
							<option key={place.rt_id} value={`rt:${place.rt_id}`}>
								{rtLabel(place, term)}
							</option>
						))}
					</optgroup>
				);
			})}
		</NativeSelect>
	);
}

function ResidentRegister() {
	const id = useId();
	const sudo = useSudo();
	const progress = useGetPopulationProgress();
	const [scope, setScope] = useState(VILLAGE);
	const [apart, setApart] = useState(false);
	return (
		<WhenLoaded query={progress} what="Daftar RT">
			{({ rts }) => (
				<PrintButton
					label="Cetak buku induk"
					note={NUMBERS}
					asks="paper and signers"
					print={(paper, signers) =>
						sudo(() =>
							printResidentRegister({
								scope: scopeOf(scope),
								family_per_page: apart,
								signed: { paper, ...signers },
							}),
						)
					}
				>
					{({ busy, changed }) => (
						<>
							<Field>
								<FieldLabel htmlFor={`${id}-scope`}>Warga</FieldLabel>
								<ScopePicker
									id={`${id}-scope`}
									rts={rts}
									value={scope}
									disabled={busy}
									onChange={(next) => {
										setScope(next);
										changed();
									}}
								/>
							</Field>
							<Label className="gap-2.5">
								<Checkbox
									checked={apart}
									disabled={busy}
									onCheckedChange={(on) => {
										setApart(on);
										changed();
									}}
								/>
								Satu keluarga per halaman
							</Label>
						</>
					)}
				</PrintButton>
			)}
		</WhenLoaded>
	);
}

type PrintMonth = (month: string, signed: SignedPaper) => Promise<Blob>;

/** B.2 or B.3, of which there is none before the lock. */
function OfAMonth({
	label,
	print,
}: Readonly<{ label: string; print: PrintMonth }>) {
	const { session } = useRouteContext({ from: "/admin" });
	const months = useListMonths({
		query: { enabled: session.population_locked },
	});
	if (!session.population_locked) {
		return (
			<p className="text-muted-foreground">
				Tersedia setelah data awal dikunci.
			</p>
		);
	}
	return (
		<WhenLoaded query={months} what="Daftar bulan">
			{(lines) =>
				lines.length > 0 ? (
					<ChosenMonth label={label} print={print} months={lines} />
				) : (
					<p className="text-muted-foreground">Tersedia mulai bulan depan.</p>
				)
			}
		</WhenLoaded>
	);
}

function ChosenMonth({
	label,
	print,
	months,
}: Readonly<{ label: string; print: PrintMonth; months: MonthLine[] }>) {
	const id = useId();
	const [chosen, setChosen] = useState<string | null>(null);
	// What goes to the district is the last month that is over.
	const line =
		months.find(({ month }) => month === chosen) ??
		months.find(({ ended }) => ended) ??
		months[0];
	if (!line) return null;
	return (
		<MonthPrint label={label} line={line} print={print}>
			{({ busy, changed }) => (
				<Field>
					<FieldLabel htmlFor={`${id}-month`}>Bulan</FieldLabel>
					<NativeSelect
						id={`${id}-month`}
						value={line.month}
						disabled={busy}
						onChange={(event) => {
							setChosen(event.target.value);
							changed();
						}}
					>
						{months.map((line) => (
							<option key={line.month} value={line.month}>
								{monthName(line.month)} ({monthStatus(line).short})
							</option>
						))}
					</NativeSelect>
				</Field>
			)}
		</MonthPrint>
	);
}

function StayRegister() {
	const id = useId();
	const sudo = useSudo();
	const today = useToday();
	const [year, setYear] = useState(today.slice(0, 4));
	return (
		<PrintButton
			label="Cetak buku penduduk sementara"
			note="Berisi nomor identitas lengkap. Simpan baik-baik."
			asks="paper and signers"
			print={(paper, signers) =>
				sudo(() =>
					printStayRegister({
						year: Number(year),
						signed: { paper, ...signers },
					}),
				)
			}
		>
			{({ busy, changed }) => (
				<Field>
					<FieldLabel htmlFor={`${id}-year`}>Tahun datang</FieldLabel>
					<Input
						id={`${id}-year`}
						inputMode="numeric"
						autoComplete="off"
						required
						pattern="\d{4}"
						maxLength={4}
						value={year}
						disabled={busy}
						onChange={(event) => {
							setYear(event.target.value.replace(/\D/g, ""));
							changed();
						}}
					/>
				</Field>
			)}
		</PrintButton>
	);
}

function CheckList() {
	const id = useId();
	const progress = useGetPopulationProgress();
	const [rtId, setRtId] = useState("");
	return (
		<WhenLoaded query={progress} what="Daftar RT">
			{({ rts }) =>
				rts.length > 0 ? (
					<PrintButton
						label="Cetak daftar periksa"
						print={(paper) => printCheckList(rtId, { paper })}
					>
						{({ busy, changed }) => (
							<Field>
								<FieldLabel htmlFor={`${id}-rt`}>RT</FieldLabel>
								<PlacePicker
									id={`${id}-rt`}
									required
									placeholder="Pilih RT"
									value={rtId}
									disabled={busy}
									onChange={(next) => {
										setRtId(next);
										changed();
									}}
								/>
							</Field>
						)}
					</PrintButton>
				) : (
					<p className="text-muted-foreground">
						Isi RW dan RT di menu Wilayah dulu
					</p>
				)
			}
		</WhenLoaded>
	);
}
