import { createFileRoute } from "@tanstack/react-router";
import { useMemo, useState } from "react";
import { RealisationEditor } from "@/admin/apbdes/realisation-editor";
import { NEW_VERSION } from "@/admin/apbdes/shared";
import { VersionEditor } from "@/admin/apbdes/version-editor";
import { useDocumentTitle } from "@/admin/document-title";
import { AdminPage, PageError, PageLoading } from "@/admin/page";
import { RequirePermission } from "@/admin/require-permission";
import { leaveForm } from "@/admin/unsaved-guard";
import {
	useGetApbdesYear,
	useListApbdesYears,
} from "@/api/generated/apbdes/apbdes";
import type { ApbdesVersion, ApbdesYear } from "@/api/generated/model";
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
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { versionTabLabel } from "@/lib/apbdes";
import { messageFor } from "@/lib/errors";

export const Route = createFileRoute("/admin/situs/apbdes")({
	component: () => {
		useDocumentTitle("Ringkasan APBDes");
		return (
			<RequirePermission permission="budget.manage">
				<ApbdesPage />
			</RequirePermission>
		);
	},
});

const REALISATION = "realisasi";

// ---------------------------------------------------------------------------
// The page: the year, then what is known about it.

const HEAD = {
	title: "Ringkasan APBDes",
	description:
		"Per tahun anggaran, dalam rupiah penuh. Yang disimpan langsung tampil di situs.",
};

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
			<AdminPage {...HEAD}>
				<PageError>{messageFor(years.error.messageCode)}</PageError>
			</AdminPage>
		);
	}
	if (!years.data) {
		return (
			<AdminPage {...HEAD}>
				<PageLoading />
			</AdminPage>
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
		<AdminPage
			{...HEAD}
			actions={
				<>
					{options.length > 0 && year !== null ? (
						<Select
							items={options.map((value) => ({
								value: String(value),
								label: String(value),
							}))}
							value={String(year)}
							onValueChange={(value) =>
								value && leaveForm(() => setPicked(Number(value)))
							}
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
						onClick={() => leaveForm(() => setAskYear(true))}
					>
						Tahun anggaran baru
					</Button>
				</>
			}
		>
			{year === null ? (
				<p className="text-sm/relaxed text-muted-foreground">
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
		</AdminPage>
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
							className="text-sm/relaxed text-destructive empty:hidden"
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
		<div className="flex flex-1 flex-col gap-4">
			<Tabs
				className="flex-1"
				value={current}
				onValueChange={(value) => leaveForm(() => setTab(String(value)))}
			>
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
							onClick={() =>
								leaveForm(() => {
									setAdding(true);
									setTab(NEW_VERSION);
								})
							}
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
