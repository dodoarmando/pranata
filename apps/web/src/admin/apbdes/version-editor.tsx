import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";
import { useAmountsForm } from "@/admin/amounts-form";
import { AmountsCards, ShareBar } from "@/admin/apbdes/amount-fields";
import {
	ConfirmDeleteDialog,
	NEW_VERSION,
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
	useCreateApbdesVersion,
	useDeleteApbdesVersion,
	usePutApbdesVersion,
} from "@/api/generated/apbdes/apbdes";
import type { ApbdesVersion, ApbdesYear } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	basisPoints,
	LINE_LABELS,
	SPENDING_KEYS,
	toAmounts,
	toValues,
	versionLabel,
	zeroValues,
} from "@/lib/apbdes";
import { messageFor } from "@/lib/errors";
import { formatDate } from "@/lib/tenure-labels";

export function VersionEditor({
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
	const form = useAmountsForm(
		prefill ? toValues(prefill.amounts) : zeroValues(),
	);
	const [adoptedOn, setAdoptedOn] = useState(prefill?.adopted_on ?? "");
	const [dateError, setDateError] = useState<string | null>(null);
	const [updatedAt, setUpdatedAt] = useState(version?.updated_at ?? "");
	const create = useCreateApbdesVersion();
	const put = usePutApbdesVersion();
	const remove = useDeleteApbdesVersion();
	const yearKey = getGetApbdesYearQueryKey(year);
	const label = versionLabel(version?.number ?? number ?? 1);
	const removal = useSudoDelete({
		remove: () => remove.mutateAsync({ id: version?.id ?? "" }),
		success: `${label} dihapus.`,
		done: () => {
			queryClient.setQueryData<ApbdesYear>(yearKey, (current) =>
				current
					? {
							...current,
							versions: current.versions.filter(
								(one) => one.id !== version?.id,
							),
						}
					: current,
			);
			refresh();
			onDeleted?.();
		},
	});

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

	const guard = useUnsavedGuard({ values: form.values, adoptedOn }, updatedAt);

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

	return (
		<div className="flex flex-col gap-5">
			<FormSection
				title={label}
				description={
					version
						? `Ditetapkan ${formatDate(version.adopted_on)}`
						: "Belum disimpan."
				}
			>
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
						className="text-sm/relaxed text-destructive empty:hidden"
					>
						{dateError}
					</p>
				</div>
			</FormSection>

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
			{guard}
			<SaveBar
				pending={create.isPending || put.isPending}
				onSave={() => void submit()}
			>
				{onCancel ? (
					<Button
						type="button"
						variant="ghost"
						onClick={() => leaveForm(onCancel)}
					>
						Batal
					</Button>
				) : null}
				{version && isLatest ? (
					<Button
						type="button"
						variant="destructive"
						onClick={() => removal.setOpen(true)}
					>
						Hapus versi ini
					</Button>
				) : null}
			</SaveBar>
			<ConfirmDeleteDialog
				open={removal.open}
				title={`Hapus ${label}?`}
				description={
					isOnly
						? "Ini versi satu-satunya tahun ini: realisasi tahun ini ikut terhapus."
						: "Versi sebelumnya menjadi versi terbaru di situs desa."
				}
				busy={remove.isPending}
				onConfirm={() => void removal.confirm()}
				onClose={() => removal.setOpen(false)}
			/>
		</div>
	);
}
