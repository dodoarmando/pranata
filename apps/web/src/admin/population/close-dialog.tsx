import { type FormEvent, type Ref, useRef, useState } from "react";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { closed } from "@/admin/population/month-change";
import { monthName, monthPath } from "@/admin/population/months";
import { PaperField } from "@/admin/population/print-dialog";
import { peopleIn } from "@/admin/population/recap-table";
import { useSignerFields } from "@/admin/population/signer-fields";
import {
	useMonthChange,
	useMonthChanging,
} from "@/admin/population/use-month-change";
import type { MonthDetail, Paper, SignedPaper } from "@/api/generated/model";
import { closeMonth } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { formatCount } from "@/lib/format-count";

// Two books are laid out, after those of others.
const TIMEOUT_MS = 120_000;

interface CloseProps {
	detail: MonthDetail;
	onClose: () => void;
	/** Something was recorded meanwhile, so the month is still open. */
	onChanged: () => void;
}

/** Asks who signs, and closes the month: its books are made and kept (D-82). */
export function CloseDialog({
	open,
	...props
}: Readonly<CloseProps & { open: boolean }>) {
	const busy = useMonthChanging();
	// Else the focus goes past the signers that still load, to a field below.
	const title = useRef<HTMLHeadingElement>(null);
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => !next && !busy && props.onClose()}
		>
			<DialogContent
				initialFocus={title}
				className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md"
			>
				<CloseForm {...props} titleRef={title} />
			</DialogContent>
		</Dialog>
	);
}

export function CloseForm({
	detail,
	onClose,
	onChanged,
	titleRef,
}: Readonly<CloseProps & { titleRef?: Ref<HTMLHeadingElement> }>) {
	// The month as it was when the dialog opened: what the User confirms. The
	// page behind may be read again meanwhile.
	const [shown] = useState(detail);
	const { line, total } = shown;
	const name = monthName(line.month);
	const [paper, setPaper] = useState<Paper>("f4");
	const close = useMonthChange({
		month: line.month,
		change: (signed: SignedPaper, read) =>
			closed(
				{
					send: () =>
						closeMonth(monthPath(line.month), signed, {
							signal: AbortSignal.timeout(TIMEOUT_MS),
						}),
					read,
				},
				shown,
			),
		onOutcome: (outcome) => {
			onClose();
			if (outcome === "changed") onChanged();
			else if (outcome === "already") {
				toast.warning(
					`${name} ternyata sudah ditutup. Periksa penanda tangan di cetakannya.`,
				);
			} else {
				toast.success(
					`${name} sudah ditutup. Cetak bukunya untuk ditandatangani.`,
				);
			}
		},
	});
	const signers = useSignerFields({ enabled: true, disabled: close.isPending });

	function submit(event: FormEvent) {
		event.preventDefault();
		if (close.isPending || !signers.ids) return;
		close.mutate({ paper, ...signers.ids });
	}

	return (
		<form className="grid gap-4" onSubmit={submit}>
			<DialogHeader>
				<DialogTitle ref={titleRef} tabIndex={-1} className="pr-8 outline-none">
					Tutup {name}?
				</DialogTitle>
				<DialogDescription>
					Buku bulan ini dicetak dan disimpan. Selama belum ditandai terkirim,
					bulan ini masih dapat dibuka lagi.
				</DialogDescription>
			</DialogHeader>
			<p className="text-sm/relaxed">
				Pada akhir bulan tercatat {formatCount(peopleIn(total.closing))} orang
				dalam {formatCount(total.closing.families)} KK.
			</p>
			<PaperField
				id="close-paper"
				value={paper}
				disabled={close.isPending}
				onChange={setPaper}
			/>
			{signers.fields}
			{/* Always there, so that what comes up is read out. */}
			<p role="status" className="text-sm/relaxed empty:hidden">
				{close.isPending
					? "Dua buku sedang disiapkan. Tunggu sampai selesai, paling lama dua menit."
					: null}
			</p>
			{close.isError ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{actionMessage(close.error)}
				</p>
			) : null}
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={close.isPending}
					onClick={onClose}
				>
					Batal
				</Button>
				<Button type="submit" disabled={close.isPending || !signers.ids}>
					{close.isPending ? "Menutup…" : "Tutup bulan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
