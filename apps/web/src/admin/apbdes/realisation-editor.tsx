import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";
import { useAmountsForm } from "@/admin/amounts-form";
import { AmountsCards } from "@/admin/apbdes/amount-fields";
import {
	ConfirmDeleteDialog,
	reportFailure,
	SaveBar,
	useSudoDelete,
} from "@/admin/apbdes/shared";
import { FormSection } from "@/admin/page";
import { useStaleWrite } from "@/admin/stale-write";
import { leaveForm, useUnsavedGuard } from "@/admin/unsaved-guard";
import {
	getApbdesYear,
	getGetApbdesYearQueryKey,
	getListApbdesYearsQueryKey,
	useDeleteApbdesRealisation,
	usePutApbdesRealisation,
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
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	basisPoints,
	formatPercent,
	type LineValues,
	toAmounts,
	toValues,
	versionLabel,
	zeroValues,
} from "@/lib/apbdes";
import { formatRupiah } from "@/lib/rupiah";

const SEMESTERS = [
	{ value: "1", label: "Semester I (sampai 30 Juni)" },
	{ value: "2", label: "Semester II (sampai 31 Desember)" },
];
const WARNING_LABELS: Record<WarningKind, string> = {
	overrun: "Melebihi anggaran",
	decreased: "Lebih kecil dari Semester I",
};

export function RealisationEditor({
	year,
	data,
	budget,
}: Readonly<{ year: number; data: ApbdesYear; budget: ApbdesVersion }>) {
	const [semester, setSemester] = useState("1");
	return (
		<div className="flex flex-col gap-5">
			<FormSection
				title="Realisasi"
				description={
					<>
						Jumlah kumulatif sejak awal tahun, dibandingkan dengan{" "}
						{versionLabel(budget.number)}.
					</>
				}
			>
				<Select
					items={SEMESTERS}
					value={semester}
					onValueChange={(value) =>
						value && leaveForm(() => setSemester(value))
					}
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
			</FormSection>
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
	const form = useAmountsForm(
		existing ? toValues(existing.amounts) : zeroValues(),
	);
	const [updatedAt, setUpdatedAt] = useState<string | null>(
		existing?.updated_at ?? null,
	);
	const put = usePutApbdesRealisation();
	const remove = useDeleteApbdesRealisation();
	const yearKey = getGetApbdesYearQueryKey(year);
	const removal = useSudoDelete({
		remove: () => remove.mutateAsync({ year, semester }),
		success: "Realisasi dihapus.",
		done: () => {
			form.reset(zeroValues());
			setUpdatedAt(null);
			void queryClient.invalidateQueries({ queryKey: yearKey });
			void queryClient.invalidateQueries({
				queryKey: getListApbdesYearsQueryKey(),
			});
		},
	});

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

	const guard = useUnsavedGuard(form.values, updatedAt);

	async function submit() {
		if (!form.check()) return;
		try {
			await send(updatedAt);
		} catch (error) {
			stale.onError(error);
		}
	}

	return (
		<>
			<AmountsCards
				form={form}
				prefix={`r${semester}`}
				aside={(line) => (
					<div className="flex flex-wrap items-center gap-2 text-sm/relaxed text-muted-foreground">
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
			{guard}
			<SaveBar pending={put.isPending} onSave={() => void submit()}>
				{existing ? (
					<Button
						type="button"
						variant="destructive"
						onClick={() => removal.setOpen(true)}
					>
						Hapus realisasi ini
					</Button>
				) : null}
			</SaveBar>
			<ConfirmDeleteDialog
				open={removal.open}
				title={`Hapus realisasi semester ${semester === 1 ? "I" : "II"}?`}
				description="Angka realisasi semester ini hilang dari situs desa."
				busy={remove.isPending}
				onConfirm={() => void removal.confirm()}
				onClose={() => removal.setOpen(false)}
			/>
		</>
	);
}
