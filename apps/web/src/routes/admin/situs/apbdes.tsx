import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { type ReactNode, useMemo, useState } from "react";
import { toast } from "sonner";
import { type AmountsForm, useAmountsForm } from "@/admin/amounts-form";
import { RequirePermission } from "@/admin/require-permission";
import { useStaleWrite } from "@/admin/stale-write";
import { useSudo } from "@/admin/sudo";
import { SudoCancelled } from "@/admin/sudo-retry";
import { errorCode } from "@/api/fetcher";
import {
	getApbdesYear,
	getGetApbdesYearQueryKey,
	getListApbdesYearsQueryKey,
	useCreateApbdesVersion,
	useDeleteApbdesRealisation,
	useDeleteApbdesVersion,
	useGetApbdesYear,
	useListApbdesYears,
	usePutApbdesRealisation,
	usePutApbdesVersion,
} from "@/api/generated/apbdes/apbdes";
import type {
	ApbdesRealisation,
	ApbdesVersion,
	ApbdesWarning,
	ApbdesYear,
	WarningKind,
} from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
	basisPoints,
	FINANCING_KEYS,
	formatPercent,
	INCOME_KEYS,
	LINE_LABELS,
	type LineKey,
	type LineValues,
	SPENDING_KEYS,
	toAmounts,
	totals,
	toValues,
	versionLabel,
	versionTabLabel,
	zeroValues,
} from "@/lib/apbdes";
import { messageFor } from "@/lib/errors";
import { formatRupiah } from "@/lib/rupiah";
import { formatDate } from "@/lib/tenure-labels";

export const Route = createFileRoute("/admin/situs/apbdes")({
	head: () => ({ meta: [{ title: "Ringkasan APBDes · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="budget.manage">
			<ApbdesPage />
		</RequirePermission>
	),
});

const REALISATION = "realisasi";
const NEW_VERSION = "baru";
const SEMESTERS = [
	{ value: "1", label: "Semester I (sampai 30 Juni)" },
	{ value: "2", label: "Semester II (sampai 31 Desember)" },
];
const WARNING_LABELS: Record<WarningKind, string> = {
	overrun: "Melebihi anggaran",
	decreased: "Lebih kecil dari Semester I",
};

const fieldId = (prefix: string, key: LineKey) =>
	`${prefix}-${key.replace(".", "-")}`;

// ---------------------------------------------------------------------------
// The page: the year, then what is known about it.

function ApbdesPage() {
	const years = useListApbdesYears();
	const [picked, setPicked] = useState<number | null>(null);
	// Years asked for here that have no version yet, so the API does not list them.
	const [added, setAdded] = useState<number[]>([]);
	const [askYear, setAskYear] = useState(false);

	const options = useMemo(() => {
		const known = (years.data ?? []).map((summary) => summary.fiscal_year);
		return [...new Set([...known, ...added])].sort((a, b) => b - a);
	}, [years.data, added]);
	const year = picked ?? options[0] ?? null;

	if (years.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(years.error.messageCode)}
			</p>
		);
	}
	if (!years.data) {
		return (
			<div className="mx-auto flex max-w-3xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-80 w-full" />
			</div>
		);
	}

	function addYear(value: number) {
		setAdded((current) =>
			current.includes(value) ? current : [...current, value],
		);
		setPicked(value);
		setAskYear(false);
	}

	return (
		<div className="mx-auto flex max-w-3xl flex-col gap-4">
			<div>
				<h2 className="text-xl font-semibold">Ringkasan APBDes</h2>
				<p className="text-sm text-muted-foreground">
					Ringkasan APBDes per tahun anggaran, dalam rupiah penuh.
				</p>
			</div>

			<div className="flex flex-wrap items-center gap-3">
				{options.length > 0 && year !== null ? (
					<Select
						items={options.map((value) => ({
							value: String(value),
							label: String(value),
						}))}
						value={String(year)}
						onValueChange={(value) => value && setPicked(Number(value))}
					>
						<SelectTrigger aria-label="Tahun anggaran" className="w-40">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{options.map((value) => (
								<SelectItem key={value} value={String(value)}>
									{value}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				) : null}
				<Button
					type="button"
					variant="outline"
					onClick={() => setAskYear(true)}
				>
					Tahun anggaran baru
				</Button>
			</div>

			{year === null ? (
				<p className="text-sm text-muted-foreground">
					Belum ada APBDes. Mulai dengan "Tahun anggaran baru".
				</p>
			) : (
				<YearView key={year} year={year} />
			)}

			<NewYearDialog
				open={askYear}
				onClose={() => setAskYear(false)}
				onAdd={addYear}
			/>
		</div>
	);
}

function NewYearDialog({
	open,
	onClose,
	onAdd,
}: Readonly<{
	open: boolean;
	onClose: () => void;
	onAdd: (year: number) => void;
}>) {
	const [text, setText] = useState("");
	const [error, setError] = useState<string | null>(null);

	function submit() {
		const value = text.trim();
		if (!/^\d{4}$/.test(value)) {
			setError(messageFor("year_invalid"));
			return;
		}
		setText("");
		setError(null);
		onAdd(Number(value));
	}

	return (
		<Dialog
			open={open}
			onOpenChange={(next) => {
				if (!next) {
					setError(null);
					onClose();
				}
			}}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Tahun anggaran baru</DialogTitle>
					<DialogDescription>
						Tulis tahun anggaran yang APBDes-nya akan diisi.
					</DialogDescription>
				</DialogHeader>
				<form
					className="flex flex-col gap-4"
					onSubmit={(event) => {
						event.preventDefault();
						submit();
					}}
				>
					<div className="flex flex-col gap-2">
						<Label htmlFor="tahun-baru">Tahun anggaran</Label>
						<Input
							id="tahun-baru"
							name="fiscal_year"
							inputMode="numeric"
							autoComplete="off"
							maxLength={4}
							aria-invalid={error ? true : undefined}
							aria-describedby="tahun-baru-error"
							value={text}
							onChange={(event) => {
								setText(event.target.value);
								setError(null);
							}}
						/>
						<p
							id="tahun-baru-error"
							role={error ? "alert" : undefined}
							className="text-sm text-destructive empty:hidden"
						>
							{error}
						</p>
					</div>
					<DialogFooter>
						<Button type="button" variant="outline" onClick={onClose}>
							Batal
						</Button>
						<Button type="submit">Lanjut</Button>
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}

// ---------------------------------------------------------------------------
// One year: a tab per version, then the realisation.

function YearView({ year }: Readonly<{ year: number }>) {
	const query = useGetApbdesYear(year);
	const [tab, setTab] = useState<string | null>(null);
	const [adding, setAdding] = useState(false);

	if (query.isError && query.error.code !== "apbdes_year_not_found") {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(query.error.messageCode)}
			</p>
		);
	}
	if (!query.data && !query.isError) {
		return <Skeleton className="h-80 w-full" />;
	}
	const data: ApbdesYear = query.data ?? {
		fiscal_year: year,
		versions: [],
		realisations: [],
		warnings: [],
	};
	const versions = data.versions;
	const latest = versions.at(-1);

	if (!latest && !adding) {
		return (
			<Card>
				<CardHeader>
					<CardTitle>APBDes {year} belum diisi</CardTitle>
					<CardDescription>
						Isi APBDes awal dulu; perubahan dan realisasinya menyusul.
					</CardDescription>
				</CardHeader>
				<CardContent>
					<Button type="button" onClick={() => setAdding(true)}>
						Isi APBDes awal
					</Button>
				</CardContent>
			</Card>
		);
	}

	const known = new Set<string>([
		...versions.map((version) => version.id),
		...(latest ? [REALISATION] : []),
		...(adding ? [NEW_VERSION] : []),
	]);
	const current =
		tab !== null && known.has(tab)
			? tab
			: adding
				? NEW_VERSION
				: (latest?.id ?? NEW_VERSION);

	function saved(version: ApbdesVersion, created: boolean) {
		setAdding(false);
		if (created) setTab(version.id);
	}

	return (
		<div className="flex flex-col gap-4">
			<Tabs value={current} onValueChange={(value) => setTab(String(value))}>
				<div className="flex flex-wrap items-center justify-between gap-3">
					<TabsList className="h-auto flex-wrap">
						{versions.map((version) => (
							<TabsTrigger key={version.id} value={version.id}>
								{versionTabLabel(version.number)}
							</TabsTrigger>
						))}
						{adding ? (
							<TabsTrigger value={NEW_VERSION}>
								{versionTabLabel(versions.length + 1)} (baru)
							</TabsTrigger>
						) : null}
						{latest ? (
							<TabsTrigger value={REALISATION}>Realisasi</TabsTrigger>
						) : null}
					</TabsList>
					{latest && !adding ? (
						<Button
							type="button"
							variant="outline"
							onClick={() => {
								setAdding(true);
								setTab(NEW_VERSION);
							}}
						>
							Tambah perubahan APBDes
						</Button>
					) : null}
				</div>

				{versions.map((version) => (
					<TabsContent key={version.id} value={version.id}>
						<VersionEditor
							key={version.id}
							year={year}
							version={version}
							prefill={version}
							isLatest={version.id === latest?.id}
							isOnly={versions.length === 1}
							onSaved={saved}
							onDeleted={() => setTab(null)}
						/>
					</TabsContent>
				))}
				{adding ? (
					<TabsContent value={NEW_VERSION}>
						<VersionEditor
							key={NEW_VERSION}
							year={year}
							version={null}
							prefill={latest}
							number={versions.length + 1}
							isLatest={false}
							isOnly={false}
							onSaved={saved}
							onCancel={latest ? () => setAdding(false) : undefined}
						/>
					</TabsContent>
				) : null}
				{latest ? (
					<TabsContent value={REALISATION}>
						<RealisationEditor year={year} data={data} budget={latest} />
					</TabsContent>
				) : null}
			</Tabs>
		</div>
	);
}

// ---------------------------------------------------------------------------
// The fourteen inputs, shared by versions and realisations.

function AmountField({
	form,
	prefix,
	line,
	aside,
}: Readonly<{
	form: AmountsForm;
	prefix: string;
	line: LineKey;
	aside?: ReactNode;
}>) {
	const id = fieldId(prefix, line);
	const error = form.errors[line];
	return (
		<div className="flex flex-col gap-1.5">
			<Label htmlFor={id}>{LINE_LABELS[line]}</Label>
			<Input
				id={id}
				name={line}
				inputMode="numeric"
				autoComplete="off"
				className="text-right tabular-nums"
				aria-invalid={error ? true : undefined}
				aria-describedby={`${id}-error`}
				value={form.text[line]}
				onChange={(event) => form.change(line, event.target.value)}
				onBlur={() => form.blur(line)}
			/>
			<p
				id={`${id}-error`}
				role={error ? "alert" : undefined}
				className="text-sm text-destructive empty:hidden"
			>
				{error}
			</p>
			{aside}
		</div>
	);
}

// The four cards of a set of amounts. `aside` adds something under an input.
function AmountsCards({
	form,
	prefix,
	aside,
}: Readonly<{
	form: AmountsForm;
	prefix: string;
	aside: (line: LineKey, spendingTotal: number) => ReactNode;
}>) {
	const sums = totals(toAmounts(form.values));
	const group = (keys: LineKey[]) =>
		keys.map((line) => (
			<AmountField
				key={line}
				form={form}
				prefix={prefix}
				line={line}
				aside={aside(line, sums.spending)}
			/>
		));
	return (
		<>
			<Card>
				<CardHeader>
					<CardTitle>Pendapatan</CardTitle>
				</CardHeader>
				<CardContent className="grid gap-4 sm:grid-cols-2">
					{group(INCOME_KEYS)}
				</CardContent>
			</Card>
			<Card>
				<CardHeader>
					<CardTitle>Belanja per bidang</CardTitle>
				</CardHeader>
				<CardContent className="grid gap-4 sm:grid-cols-2">
					{group(SPENDING_KEYS)}
				</CardContent>
			</Card>
			<Card>
				<CardHeader>
					<CardTitle>Pembiayaan</CardTitle>
				</CardHeader>
				<CardContent className="flex flex-col gap-4">
					<div className="grid gap-4 sm:grid-cols-2">
						{group(FINANCING_KEYS)}
					</div>
					<dl>
						<Figure label="Pembiayaan netto" value={sums.net_financing} />
					</dl>
				</CardContent>
			</Card>
			<Card>
				<CardHeader>
					<CardTitle>Ringkasan</CardTitle>
				</CardHeader>
				<CardContent>
					<dl className="grid gap-3 sm:grid-cols-2">
						<Figure label="Jumlah pendapatan" value={sums.income} />
						<Figure label="Jumlah belanja" value={sums.spending} />
						<Figure label="Surplus/defisit" value={sums.surplus} />
						<Figure label="Sisa lebih (SiLPA)" value={sums.remaining} />
					</dl>
				</CardContent>
			</Card>
		</>
	);
}

function Figure({ label, value }: Readonly<{ label: string; value: number }>) {
	return (
		<div className="flex items-baseline justify-between gap-3 sm:flex-col sm:items-start">
			<dt className="text-sm text-muted-foreground">{label}</dt>
			<dd className="font-medium tabular-nums">{formatRupiah(value)}</dd>
		</div>
	);
}

function SaveBar({
	pending,
	onSave,
	children,
}: Readonly<{ pending: boolean; onSave: () => void; children?: ReactNode }>) {
	return (
		<div className="sticky bottom-0 -mx-4 flex flex-wrap items-center gap-3 border-t bg-background/95 p-3 backdrop-blur md:static md:mx-0 md:border-0 md:bg-transparent md:p-0">
			<Button type="button" size="lg" disabled={pending} onClick={onSave}>
				{pending ? "Menyimpan…" : "Simpan"}
			</Button>
			{children}
		</div>
	);
}

// What a failed write shows. A stale write has its own dialog.
function reportFailure(
	error: unknown,
	form: AmountsForm,
	setDate?: (m: string) => void,
) {
	const code = errorCode(error);
	if (code === "stale_write") return;
	const problem = (
		error as { problem?: { errors?: { field: string; code: string }[] } }
	).problem;
	form.show(problem?.errors);
	const dateError = problem?.errors?.find(
		(item) => item.field === "adopted_on",
	);
	if (dateError) setDate?.(messageFor(dateError.code));
	toast.error(messageFor(code ?? "internal_error"));
}

function ConfirmDeleteDialog({
	open,
	title,
	description,
	busy,
	onConfirm,
	onClose,
}: Readonly<{
	open: boolean;
	title: string;
	description: string;
	busy: boolean;
	onConfirm: () => void;
	onClose: () => void;
}>) {
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>{title}</DialogTitle>
					<DialogDescription>{description}</DialogDescription>
				</DialogHeader>
				<DialogFooter>
					<Button type="button" variant="outline" onClick={onClose}>
						Batal
					</Button>
					<Button
						type="button"
						variant="destructive"
						disabled={busy}
						onClick={onConfirm}
					>
						Hapus
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}

// ---------------------------------------------------------------------------
// A version: saved (`version`) or about to be (`version === null`).

function VersionEditor({
	year,
	version,
	prefill,
	number,
	isLatest,
	isOnly,
	onSaved,
	onDeleted,
	onCancel,
}: Readonly<{
	year: number;
	version: ApbdesVersion | null;
	// The amounts and date to start from: the version itself or the latest one.
	prefill: ApbdesVersion | undefined;
	number?: number;
	isLatest: boolean;
	isOnly: boolean;
	onSaved: (version: ApbdesVersion, created: boolean) => void;
	onDeleted?: () => void;
	onCancel?: () => void;
}>) {
	const queryClient = useQueryClient();
	const sudo = useSudo();
	const form = useAmountsForm(
		prefill ? toValues(prefill.amounts) : zeroValues(),
	);
	const [adoptedOn, setAdoptedOn] = useState(prefill?.adopted_on ?? "");
	const [dateError, setDateError] = useState<string | null>(null);
	const [updatedAt, setUpdatedAt] = useState(version?.updated_at ?? "");
	const [confirmDelete, setConfirmDelete] = useState(false);
	const create = useCreateApbdesVersion();
	const put = usePutApbdesVersion();
	const remove = useDeleteApbdesVersion();
	const yearKey = getGetApbdesYearQueryKey(year);
	const label = versionLabel(version?.number ?? number ?? 1);

	function refresh() {
		void queryClient.invalidateQueries({ queryKey: yearKey });
		void queryClient.invalidateQueries({
			queryKey: getListApbdesYearsQueryKey(),
		});
	}

	async function send(token: string): Promise<ApbdesVersion> {
		const amounts = toAmounts(form.values);
		try {
			if (!version) {
				const made = await create.mutateAsync({
					year,
					data: { adopted_on: adoptedOn, amounts },
				});
				queryClient.setQueryData<ApbdesYear>(yearKey, (current) => ({
					fiscal_year: year,
					realisations: current?.realisations ?? [],
					warnings: current?.warnings ?? [],
					versions: [...(current?.versions ?? []), made],
				}));
				setUpdatedAt(made.updated_at);
				refresh();
				toast.success(`${label} disimpan.`);
				onSaved(made, true);
				return made;
			}
			const saved = await put.mutateAsync({
				id: version.id,
				data: { adopted_on: adoptedOn, amounts, updated_at: token },
			});
			queryClient.setQueryData<ApbdesYear>(yearKey, (current) =>
				current
					? {
							...current,
							versions: current.versions.map((one) =>
								one.id === saved.id ? saved : one,
							),
						}
					: current,
			);
			setUpdatedAt(saved.updated_at);
			refresh();
			toast.success(`${label} disimpan.`);
			onSaved(saved, false);
			return saved;
		} catch (error) {
			reportFailure(error, form, setDateError);
			throw error;
		}
	}

	const stale = useStaleWrite({
		refetch: async () => {
			const latest = await getApbdesYear(year);
			const found = latest.versions.find((one) => one.id === version?.id);
			if (!found) throw new Error("version gone");
			return found;
		},
		resend: send,
		discard: (latest) => {
			form.reset(toValues(latest.amounts));
			setAdoptedOn(latest.adopted_on);
			setUpdatedAt(latest.updated_at);
			setDateError(null);
			refresh();
			toast.success("Data terbaru dimuat.");
		},
	});

	async function submit() {
		setDateError(null);
		const datePresent = adoptedOn !== "";
		if (!datePresent) setDateError(messageFor("required"));
		if (!form.check() || !datePresent) return;
		try {
			await send(updatedAt);
		} catch (error) {
			stale.onError(error);
		}
	}

	async function confirmRemoval() {
		if (!version) return;
		try {
			await sudo(() => remove.mutateAsync({ id: version.id }));
			setConfirmDelete(false);
			toast.success(`${label} dihapus.`);
			queryClient.setQueryData<ApbdesYear>(yearKey, (current) =>
				current
					? {
							...current,
							versions: current.versions.filter((one) => one.id !== version.id),
						}
					: current,
			);
			refresh();
			onDeleted?.();
		} catch (error) {
			if (error instanceof SudoCancelled) return;
			setConfirmDelete(false);
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		}
	}

	return (
		<div className="flex flex-col gap-4">
			<Card>
				<CardHeader>
					<CardTitle>{label}</CardTitle>
					<CardDescription>
						{version
							? `Ditetapkan ${formatDate(version.adopted_on)}`
							: "Belum disimpan."}
					</CardDescription>
				</CardHeader>
				<CardContent>
					<div className="flex max-w-xs flex-col gap-2">
						<Label htmlFor={`tanggal-${version?.id ?? NEW_VERSION}`}>
							Tanggal penetapan
						</Label>
						<Input
							id={`tanggal-${version?.id ?? NEW_VERSION}`}
							name="adopted_on"
							type="date"
							aria-invalid={dateError ? true : undefined}
							aria-describedby={`tanggal-${version?.id ?? NEW_VERSION}-error`}
							value={adoptedOn}
							onChange={(event) => {
								setAdoptedOn(event.target.value);
								setDateError(null);
							}}
						/>
						<p
							id={`tanggal-${version?.id ?? NEW_VERSION}-error`}
							role={dateError ? "alert" : undefined}
							className="text-sm text-destructive empty:hidden"
						>
							{dateError}
						</p>
					</div>
				</CardContent>
			</Card>

			<AmountsCards
				form={form}
				prefix={`v-${version?.id ?? NEW_VERSION}`}
				aside={(line, spendingTotal) =>
					SPENDING_KEYS.includes(line) ? (
						<ShareBar
							label={LINE_LABELS[line]}
							bp={basisPoints(form.values[line], spendingTotal)}
						/>
					) : null
				}
			/>

			{stale.dialog}
			<SaveBar
				pending={create.isPending || put.isPending}
				onSave={() => void submit()}
			>
				{onCancel ? (
					<Button type="button" variant="ghost" onClick={onCancel}>
						Batal
					</Button>
				) : null}
				{version && isLatest ? (
					<Button
						type="button"
						variant="destructive"
						onClick={() => setConfirmDelete(true)}
					>
						Hapus versi ini
					</Button>
				) : null}
			</SaveBar>
			<ConfirmDeleteDialog
				open={confirmDelete}
				title={`Hapus ${label}?`}
				description={
					isOnly
						? "Ini versi satu-satunya tahun ini: realisasi tahun ini ikut terhapus."
						: "Versi sebelumnya menjadi versi terbaru di situs desa."
				}
				busy={remove.isPending}
				onConfirm={() => void confirmRemoval()}
				onClose={() => setConfirmDelete(false)}
			/>
		</div>
	);
}

function ShareBar({
	label,
	bp,
}: Readonly<{ label: string; bp: number | null }>) {
	return (
		<div className="flex items-center gap-3">
			<Progress
				value={bp === null ? 0 : bp / 100}
				aria-label={`Porsi ${label} dari total belanja`}
			/>
			<span className="w-16 shrink-0 text-right text-sm tabular-nums text-muted-foreground">
				{formatPercent(bp)}
			</span>
		</div>
	);
}

// ---------------------------------------------------------------------------
// The cumulative realisation of one semester, against the latest budget.

function RealisationEditor({
	year,
	data,
	budget,
}: Readonly<{ year: number; data: ApbdesYear; budget: ApbdesVersion }>) {
	const [semester, setSemester] = useState("1");
	return (
		<div className="flex flex-col gap-4">
			<Card>
				<CardHeader>
					<CardTitle>Realisasi</CardTitle>
					<CardDescription>
						Jumlah kumulatif sejak awal tahun, dibandingkan dengan{" "}
						{versionLabel(budget.number)}.
					</CardDescription>
				</CardHeader>
				<CardContent>
					<Select
						items={SEMESTERS}
						value={semester}
						onValueChange={(value) => value && setSemester(value)}
					>
						<SelectTrigger aria-label="Semester" className="w-72">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{SEMESTERS.map((item) => (
								<SelectItem key={item.value} value={item.value}>
									{item.label}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</CardContent>
			</Card>
			<SemesterForm
				key={semester}
				year={year}
				semester={Number(semester)}
				existing={data.realisations.find(
					(one) => one.semester === Number(semester),
				)}
				warnings={data.warnings.filter(
					(one) => one.semester === Number(semester),
				)}
				budget={toValues(budget.amounts)}
			/>
		</div>
	);
}

function SemesterForm({
	year,
	semester,
	existing,
	warnings,
	budget,
}: Readonly<{
	year: number;
	semester: number;
	existing: ApbdesRealisation | undefined;
	warnings: ApbdesWarning[];
	budget: LineValues;
}>) {
	const queryClient = useQueryClient();
	const sudo = useSudo();
	const form = useAmountsForm(
		existing ? toValues(existing.amounts) : zeroValues(),
	);
	const [updatedAt, setUpdatedAt] = useState<string | null>(
		existing?.updated_at ?? null,
	);
	const [confirmDelete, setConfirmDelete] = useState(false);
	const put = usePutApbdesRealisation();
	const remove = useDeleteApbdesRealisation();
	const yearKey = getGetApbdesYearQueryKey(year);

	function tokenOf(saved: ApbdesYear): string | null {
		return (
			saved.realisations.find((one) => one.semester === semester)?.updated_at ??
			null
		);
	}

	async function send(token: string | null): Promise<ApbdesYear> {
		try {
			const saved = await put.mutateAsync({
				year,
				semester,
				data: { amounts: toAmounts(form.values), updated_at: token },
			});
			queryClient.setQueryData(yearKey, saved);
			setUpdatedAt(tokenOf(saved));
			void queryClient.invalidateQueries({
				queryKey: getListApbdesYearsQueryKey(),
			});
			toast.success(
				`Realisasi semester ${semester === 1 ? "I" : "II"} disimpan.`,
			);
			return saved;
		} catch (error) {
			reportFailure(error, form);
			throw error;
		}
	}

	const stale = useStaleWrite({
		refetch: async () => {
			const latest = await getApbdesYear(year);
			const found = latest.realisations.find(
				(one) => one.semester === semester,
			);
			if (!found) throw new Error("realisation gone");
			return found;
		},
		resend: send,
		discard: (latest) => {
			form.reset(toValues(latest.amounts));
			setUpdatedAt(latest.updated_at);
			void queryClient.invalidateQueries({ queryKey: yearKey });
			toast.success("Data terbaru dimuat.");
		},
	});

	async function submit() {
		if (!form.check()) return;
		try {
			await send(updatedAt);
		} catch (error) {
			stale.onError(error);
		}
	}

	async function confirmRemoval() {
		try {
			await sudo(() => remove.mutateAsync({ year, semester }));
			setConfirmDelete(false);
			toast.success("Realisasi dihapus.");
			form.reset(zeroValues());
			setUpdatedAt(null);
			void queryClient.invalidateQueries({ queryKey: yearKey });
			void queryClient.invalidateQueries({
				queryKey: getListApbdesYearsQueryKey(),
			});
		} catch (error) {
			if (error instanceof SudoCancelled) return;
			setConfirmDelete(false);
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		}
	}

	return (
		<>
			<AmountsCards
				form={form}
				prefix={`r${semester}`}
				aside={(line) => (
					<div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
						<span>
							Anggaran {formatRupiah(budget[line])} ·{" "}
							{formatPercent(basisPoints(form.values[line], budget[line]))}
						</span>
						{warnings
							.filter((warning) => warning.line === line)
							.map((warning) => (
								<Badge key={warning.kind} variant="destructive">
									{WARNING_LABELS[warning.kind]}
								</Badge>
							))}
					</div>
				)}
			/>
			{stale.dialog}
			<SaveBar pending={put.isPending} onSave={() => void submit()}>
				{existing ? (
					<Button
						type="button"
						variant="destructive"
						onClick={() => setConfirmDelete(true)}
					>
						Hapus realisasi ini
					</Button>
				) : null}
			</SaveBar>
			<ConfirmDeleteDialog
				open={confirmDelete}
				title={`Hapus realisasi semester ${semester === 1 ? "I" : "II"}?`}
				description="Angka realisasi semester ini hilang dari situs desa."
				busy={remove.isPending}
				onConfirm={() => void confirmRemoval()}
				onClose={() => setConfirmDelete(false)}
			/>
		</>
	);
}
