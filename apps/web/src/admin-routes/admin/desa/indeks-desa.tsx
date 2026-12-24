import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { useDocumentTitle } from "@/admin/document-title";
import { errorMessage } from "@/admin/government/error-message";
import { Empty, RowMenu } from "@/admin/government/shared";
import { RequirePermission } from "@/admin/require-permission";
import {
	getListIndeksDesaEditionsQueryKey,
	useCreateIndeksDesaEdition,
	useDeleteIndeksDesaEdition,
	useListIndeksDesaEditions,
	useUpdateIndeksDesaEdition,
} from "@/api/generated/indeks-desa/indeks-desa";
import type {
	DimensionScore,
	Edition,
	EditionStatus,
	Scale,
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
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { messageFor } from "@/lib/errors";
import {
	DIMENSION_LABELS,
	formatScore,
	parseScore,
	SCALE_DIMENSIONS,
	STATUS_LABELS,
	scaleForYear,
} from "@/lib/indeks-desa";

export const Route = createFileRoute("/admin/desa/indeks-desa")({
	component: () => {
		useDocumentTitle("Indeks Desa");
		return (
			<RequirePermission permission="village.manage">
				<IndeksDesaPage />
			</RequirePermission>
		);
	},
});

const STATUS_ITEMS = (Object.keys(STATUS_LABELS) as EditionStatus[]).map(
	(value) => ({ value, label: STATUS_LABELS[value] }),
);

const SCALE_HINTS: Record<Scale, string> = {
	idm: "Skala IDM 0–1, empat desimal, mis. 0,7142.",
	indeks_desa: "Skala Indeks Desa 0–100, dua desimal, mis. 72,48.",
};

/** "2023 · IDM" before 2024, the bare year after. */
function yearLabel(edition: Edition): string {
	return edition.scale === "idm" ? `${edition.year} · IDM` : `${edition.year}`;
}

type DialogTarget = { kind: "create" } | { kind: "edit"; edition: Edition };

function IndeksDesaPage() {
	const queryClient = useQueryClient();
	const editions = useListIndeksDesaEditions();
	const remove = useDeleteIndeksDesaEdition();
	const [selected, setSelected] = useState<string | null>(null);
	const [target, setTarget] = useState<DialogTarget | null>(null);
	const [removing, setRemoving] = useState<Edition | null>(null);

	if (editions.isError) {
		return (
			<p role="alert" className="text-destructive">
				{errorMessage(editions.error)}
			</p>
		);
	}
	if (!editions.data) {
		return (
			<div className="mx-auto flex max-w-5xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-64 w-full" />
			</div>
		);
	}
	const list = editions.data;
	const current = list.find((e) => e.id === selected) ?? list[0] ?? null;
	const refresh = () =>
		queryClient.invalidateQueries({
			queryKey: getListIndeksDesaEditionsQueryKey(),
		});

	async function destroy(edition: Edition) {
		try {
			await remove.mutateAsync({ id: edition.id });
			toast.success("Edisi dihapus.");
		} catch (error) {
			toast.error(errorMessage(error));
		}
		setRemoving(null);
		await refresh();
	}

	return (
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div className="grid gap-1">
					<h2 className="text-2xl font-semibold">Indeks Desa</h2>
					<p className="text-xs/relaxed text-muted-foreground">
						Skor dan status dari kementerian. Edisi dinamai menurut tahun
						pengumpulan data.
					</p>
				</div>
				<Button type="button" onClick={() => setTarget({ kind: "create" })}>
					<PlusIcon data-icon="inline-start" />
					Tambah edisi
				</Button>
			</div>

			<p className="text-xs/relaxed text-muted-foreground">
				Tahun sebelum 2024 adalah Indeks Desa Membangun (IDM), disimpan sebagai
				riwayat.
			</p>

			{list.length === 0 ? (
				<Empty>Belum ada edisi.</Empty>
			) : (
				<Card size="sm">
					<CardContent>
						<Table>
							<TableHeader>
								<TableRow>
									<TableHead>Tahun</TableHead>
									<TableHead>Skor</TableHead>
									<TableHead>Status</TableHead>
									<TableHead>
										<span className="sr-only">Aksi</span>
									</TableHead>
								</TableRow>
							</TableHeader>
							<TableBody>
								{list.map((edition) => (
									<TableRow key={edition.id}>
										<TableCell>
											<Button
												type="button"
												variant="ghost"
												size="sm"
												aria-current={edition.id === current?.id}
												className="font-medium aria-[current=true]:ring-1 aria-[current=true]:ring-foreground/30"
												onClick={() => setSelected(edition.id)}
											>
												{yearLabel(edition)}
											</Button>
										</TableCell>
										<TableCell>
											{formatScore(edition.score_units, edition.scale)}
										</TableCell>
										<TableCell>
											<Badge variant="secondary">
												{STATUS_LABELS[edition.status]}
											</Badge>
										</TableCell>
										<TableCell className="text-right">
											<RowMenu label={`Menu edisi ${yearLabel(edition)}`}>
												<DropdownMenuItem
													onClick={() => setTarget({ kind: "edit", edition })}
												>
													Ubah
												</DropdownMenuItem>
												<DropdownMenuItem onClick={() => setRemoving(edition)}>
													Hapus
												</DropdownMenuItem>
											</RowMenu>
										</TableCell>
									</TableRow>
								))}
							</TableBody>
						</Table>
					</CardContent>
				</Card>
			)}

			{current ? <DimensionCard edition={current} /> : null}

			<EditionDialog
				target={target}
				onClose={() => setTarget(null)}
				onSaved={async (saved) => {
					await refresh();
					setSelected(saved.id);
				}}
			/>

			<Dialog
				open={removing !== null}
				onOpenChange={(open) => {
					if (!open) setRemoving(null);
				}}
			>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>Hapus edisi</DialogTitle>
						<DialogDescription>
							Hapus edisi {removing ? yearLabel(removing) : ""} beserta skor
							dimensinya? Edisi yang sudah dihapus tidak dapat dikembalikan.
						</DialogDescription>
					</DialogHeader>
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							onClick={() => setRemoving(null)}
						>
							Batal
						</Button>
						<Button
							type="button"
							variant="destructive"
							disabled={remove.isPending}
							onClick={() => removing && void destroy(removing)}
						>
							Hapus
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</div>
	);
}

function DimensionCard({ edition }: Readonly<{ edition: Edition }>) {
	return (
		<Card>
			<CardHeader>
				<CardTitle>Edisi {yearLabel(edition)}</CardTitle>
				<CardDescription>
					Skor {formatScore(edition.score_units, edition.scale)}, status{" "}
					{STATUS_LABELS[edition.status]}.
				</CardDescription>
			</CardHeader>
			<CardContent className="grid gap-3">
				{edition.dimensions.length === 0 ? (
					<Empty>Belum ada skor dimensi.</Empty>
				) : (
					edition.dimensions.map((d) => (
						<div key={d.dimension} className="grid gap-1">
							<div className="flex items-baseline justify-between gap-3 text-xs/relaxed">
								<span>{DIMENSION_LABELS[d.dimension]}</span>
								<span className="font-medium tabular-nums">
									{formatScore(d.score_units, edition.scale)}
								</span>
							</div>
							<Progress
								value={d.score_units / 100}
								aria-label={DIMENSION_LABELS[d.dimension]}
							/>
						</div>
					))
				)}
			</CardContent>
		</Card>
	);
}

function EditionDialog({
	target,
	onClose,
	onSaved,
}: Readonly<{
	target: DialogTarget | null;
	onClose: () => void;
	onSaved: (saved: Edition) => void | Promise<void>;
}>) {
	return (
		<Dialog
			open={target !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		>
			<DialogContent>
				{target ? (
					<EditionForm
						key={target.kind === "edit" ? target.edition.id : "create"}
						edition={target.kind === "edit" ? target.edition : null}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function EditionForm({
	edition,
	onClose,
	onSaved,
}: Readonly<{
	edition: Edition | null;
	onClose: () => void;
	onSaved: (saved: Edition) => void | Promise<void>;
}>) {
	const create = useCreateIndeksDesaEdition();
	const update = useUpdateIndeksDesaEdition();
	const [year, setYear] = useState(edition ? String(edition.year) : "");
	const [score, setScore] = useState(
		edition ? formatScore(edition.score_units, edition.scale) : "",
	);
	const [status, setStatus] = useState<EditionStatus | null>(
		edition?.status ?? null,
	);
	// Typed text per dimension, so a year that swaps the scale and back loses nothing.
	const [dimensions, setDimensions] = useState<Record<string, string>>(
		Object.fromEntries(
			(edition?.dimensions ?? []).map((d) => [
				d.dimension,
				formatScore(d.score_units, edition?.scale ?? "indeks_desa"),
			]),
		),
	);
	const [error, setError] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	const yearNumber = /^\d{4}$/.test(year.trim()) ? Number(year.trim()) : null;
	const scale = scaleForYear(yearNumber ?? new Date().getFullYear());
	const incomplete = yearNumber === null || score.trim() === "" || !status;

	async function save() {
		if (incomplete || pending) return;
		const scoreUnits = parseScore(score, scale);
		const entered: DimensionScore[] = [];
		let valid = scoreUnits !== null;
		for (const dimension of SCALE_DIMENSIONS[scale]) {
			const text = (dimensions[dimension] ?? "").trim();
			if (text === "") continue;
			const units = parseScore(text, scale);
			if (units === null) valid = false;
			else entered.push({ dimension, score_units: units });
		}
		if (!valid || scoreUnits === null) {
			setError(messageFor("score_invalid"));
			return;
		}
		setError(null);
		const data = {
			year: yearNumber,
			score_units: scoreUnits,
			status,
			dimensions: entered,
		};
		try {
			const saved = edition
				? await update.mutateAsync({
						id: edition.id,
						data: { ...data, updated_at: edition.updated_at },
					})
				: await create.mutateAsync({ data });
			toast.success("Edisi disimpan.");
			await onSaved(saved);
			onClose();
		} catch (failure) {
			setError(errorMessage(failure));
		}
	}

	return (
		<form
			className="grid gap-4"
			onSubmit={(event) => {
				event.preventDefault();
				void save();
			}}
		>
			<DialogHeader>
				<DialogTitle>{edition ? "Ubah edisi" : "Tambah edisi"}</DialogTitle>
				<DialogDescription>
					Salin skor dan status dari publikasi kementerian.
				</DialogDescription>
			</DialogHeader>
			<Field>
				<FieldLabel htmlFor="edition-year">Tahun</FieldLabel>
				<Input
					id="edition-year"
					inputMode="numeric"
					maxLength={4}
					autoComplete="off"
					value={year}
					onChange={(e) => setYear(e.target.value)}
				/>
				<FieldDescription>Tahun pengumpulan data.</FieldDescription>
			</Field>
			<Field>
				<FieldLabel htmlFor="edition-score">Skor</FieldLabel>
				<Input
					id="edition-score"
					inputMode="decimal"
					autoComplete="off"
					value={score}
					onChange={(e) => setScore(e.target.value)}
				/>
				<FieldDescription>{SCALE_HINTS[scale]}</FieldDescription>
			</Field>
			<Field>
				<FieldLabel htmlFor="edition-status">Status</FieldLabel>
				<Select
					items={STATUS_ITEMS}
					value={status}
					onValueChange={(value) => setStatus(value)}
				>
					<SelectTrigger id="edition-status" className="w-full">
						<SelectValue placeholder="Pilih status" />
					</SelectTrigger>
					<SelectContent>
						{STATUS_ITEMS.map((item) => (
							<SelectItem key={item.value} value={item.value}>
								{item.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			</Field>
			<div className="grid gap-3 sm:grid-cols-2">
				{SCALE_DIMENSIONS[scale].map((dimension) => (
					<Field key={dimension}>
						<FieldLabel htmlFor={`edition-${dimension}`}>
							{DIMENSION_LABELS[dimension]}
						</FieldLabel>
						<Input
							id={`edition-${dimension}`}
							inputMode="decimal"
							autoComplete="off"
							placeholder="Opsional"
							value={dimensions[dimension] ?? ""}
							onChange={(e) =>
								setDimensions({ ...dimensions, [dimension]: e.target.value })
							}
						/>
					</Field>
				))}
			</div>
			{error ? (
				<p role="alert" className="text-xs/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button type="submit" disabled={incomplete || pending}>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
