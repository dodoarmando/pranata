import { type FormEvent, useId, useState } from "react";
import { actionMessage } from "@/admin/government/error-message";
import { otherLock } from "@/admin/population/lock-outcome";
import { monthName } from "@/admin/population/months";
import {
	LOCK_TIMEOUT_MS,
	useLockChange,
	useLockChanging,
} from "@/admin/population/use-lock-change";
import { SudoCancelled } from "@/admin/sudo-retry";
import type { LockCheck, LockInput } from "@/api/generated/model";
import {
	getPopulationStatus,
	lockBaseline,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { NativeSelect } from "@/components/ui/native-select";
import { formatCount } from "@/lib/format-count";

const EFFECTS = [
	"Orang dan keluarga tidak dapat dihapus lagi.",
	"Kelahiran, kematian, kedatangan, dan kepindahan dicatat sebagai peristiwa.",
	"Data tidak dapat diimpor dari berkas lagi.",
	"Jumlah penduduk langsung tampil di situs desa, tanpa nama.",
	"Penguncian hanya dapat dibatalkan selama belum ada perubahan apa pun yang dicatat, termasuk pindah RT dan perbaikan jenis kelamin atau kewarganegaraan. Setelah itu bulan pertama juga tidak dapat diganti.",
];

/** Says what the lock changes, and asks for the first month (D-78). */
export function LockDialog({
	open,
	check,
	onClose,
}: Readonly<{ open: boolean; check: LockCheck; onClose: () => void }>) {
	const busy = useLockChanging();
	return (
		<Dialog open={open} onOpenChange={(next) => !next && !busy && onClose()}>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg">
				<LockForm check={check} onClose={onClose} />
			</DialogContent>
		</Dialog>
	);
}

function LockForm({
	check,
	onClose,
}: Readonly<{ check: LockCheck; onClose: () => void }>) {
	const id = useId();
	const [chosen, setChosen] = useState("");
	const [thisMonth, nextMonth] = check.first_months;
	// A month that was offered can be over by the time it is sent.
	const month = check.first_months.includes(chosen) ? chosen : "";
	const lock = useLockChange<LockInput>({
		send: lockBaseline,
		settled: "population_locked",
		done: "Data awal sudah dikunci.",
		otherwise: ({ first_month }, refusal) =>
			otherLock(first_month, refusal, () =>
				getPopulationStatus({ signal: AbortSignal.timeout(LOCK_TIMEOUT_MS) }),
			),
	});
	// A User who closes the password dialog changed their mind: nothing failed.
	const failed = lock.isError && !(lock.error instanceof SudoCancelled);

	function submit(event: FormEvent) {
		event.preventDefault();
		if (!lock.isPending) lock.mutate({ first_month: month });
	}

	return (
		<form className="grid gap-4" onSubmit={submit}>
			<DialogHeader>
				<DialogTitle className="pr-8">Kunci data awal?</DialogTitle>
				<DialogDescription>
					Sekarang tercatat {formatCount(check.people)} orang dalam{" "}
					{formatCount(check.families)} keluarga. Jumlah ini menjadi angka awal
					rekap bulanan.
				</DialogDescription>
			</DialogHeader>
			<div className="grid gap-1.5 text-sm/relaxed">
				<p>Setelah dikunci:</p>
				<ul className="grid list-disc gap-1 pl-5">
					{EFFECTS.map((effect) => (
						<li key={effect}>{effect}</li>
					))}
				</ul>
			</div>
			<Field>
				<FieldLabel htmlFor={`${id}-month`}>
					Bulan pertama yang direkap
				</FieldLabel>
				<NativeSelect
					id={`${id}-month`}
					required
					aria-describedby={`${id}-hint`}
					value={month}
					disabled={lock.isPending}
					onChange={(event) => setChosen(event.target.value)}
				>
					<option value="">Pilih bulan</option>
					{thisMonth ? (
						<option value={thisMonth}>
							{monthName(thisMonth)} (bulan ini)
						</option>
					) : null}
					{nextMonth ? (
						<option value={nextMonth}>
							{monthName(nextMonth)} (bulan depan)
						</option>
					) : null}
				</NativeSelect>
				<FieldDescription id={`${id}-hint`}>
					Kalau laporan bulan ini masih dibuat dengan cara lama, pilih bulan
					depan.
				</FieldDescription>
			</Field>
			{failed ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{actionMessage(lock.error)}
				</p>
			) : null}
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={lock.isPending}
					onClick={onClose}
				>
					Batal
				</Button>
				<Button type="submit" disabled={lock.isPending}>
					{lock.isPending ? "Mengunci…" : "Kunci data awal"}
				</Button>
			</DialogFooter>
		</form>
	);
}
