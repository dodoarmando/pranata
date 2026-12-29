import { useState } from "react";
import { actionMessage } from "@/admin/government/error-message";
import {
	useLockChange,
	useLockChanging,
} from "@/admin/population/use-lock-change";
import { SudoCancelled } from "@/admin/sudo-retry";
import {
	undoLock,
	useGetPopulationStatus,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";

/** "Batalkan penguncian", until something changes after the lock (D-78). */
export function UndoLock() {
	const status = useGetPopulationStatus();
	const [asking, setAsking] = useState(false);
	const busy = useLockChanging();
	return (
		<>
			{status.data?.can_undo ? (
				<Card className="flex-row flex-wrap items-center justify-between gap-x-6 gap-y-3 p-4">
					<p className="max-w-prose">
						Belum ada perubahan yang dicatat, jadi data awal masih dapat dibuka
						lagi untuk diperbaiki.
					</p>
					<Button
						type="button"
						variant="outline"
						onClick={() => setAsking(true)}
					>
						Batalkan penguncian
					</Button>
				</Card>
			) : null}
			{/* Also once it is too late: it says why it was refused. */}
			<Dialog open={asking} onOpenChange={(next) => !busy && setAsking(next)}>
				<DialogContent>
					<UndoForm onClose={() => setAsking(false)} />
				</DialogContent>
			</Dialog>
		</>
	);
}

function UndoForm({ onClose }: Readonly<{ onClose: () => void }>) {
	const undo = useLockChange({
		send: (_input, options) => undoLock(options),
		settled: "population_not_locked",
		done: "Penguncian dibatalkan. Data awal dapat diubah lagi.",
	});
	// A User who closes the password dialog changed their mind: nothing failed.
	const failed = undo.isError && !(undo.error instanceof SudoCancelled);
	return (
		<>
			<DialogHeader>
				<DialogTitle className="pr-8">Batalkan penguncian?</DialogTitle>
				<DialogDescription>
					Data awal dapat diubah, dihapus, dan diimpor lagi. Rekap bulanan
					berhenti sampai data dikunci kembali. Tidak ada orang atau keluarga
					yang hilang. Angka penduduk hilang dari situs desa.
				</DialogDescription>
			</DialogHeader>
			{failed ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{actionMessage(undo.error)}
				</p>
			) : null}
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={undo.isPending}
					onClick={onClose}
				>
					Tutup
				</Button>
				<Button
					type="button"
					disabled={undo.isPending}
					onClick={() => undo.mutate()}
				>
					{undo.isPending ? "Membatalkan…" : "Batalkan penguncian"}
				</Button>
			</DialogFooter>
		</>
	);
}
