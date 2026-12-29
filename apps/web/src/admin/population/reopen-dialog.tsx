import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { reopened } from "@/admin/population/month-change";
import { monthName, monthPath } from "@/admin/population/months";
import {
	useMonthChange,
	useMonthChanging,
} from "@/admin/population/use-month-change";
import { reopenMonth } from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";

const TIMEOUT_MS = 30_000;

interface ReopenProps {
	/** Its first day. */
	month: string;
	onClose: () => void;
}

/** For a mistake that turns up at signing: as if it was never closed (D-82). */
export function ReopenDialog({
	open,
	...props
}: Readonly<ReopenProps & { open: boolean }>) {
	const busy = useMonthChanging();
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => !next && !busy && props.onClose()}
		>
			<DialogContent>
				<ReopenForm {...props} />
			</DialogContent>
		</Dialog>
	);
}

export function ReopenForm({ month, onClose }: Readonly<ReopenProps>) {
	const name = monthName(month);
	const reopen = useMonthChange({
		month,
		change: (_, read) =>
			reopened({
				send: () =>
					reopenMonth(monthPath(month), {
						signal: AbortSignal.timeout(TIMEOUT_MS),
					}),
				read,
			}),
		onOutcome: () => {
			onClose();
			toast.success(`${name} dibuka lagi. Tutup lagi setelah diperbaiki.`);
		},
	});
	return (
		<>
			<DialogHeader>
				<DialogTitle className="pr-8">Buka lagi {name}?</DialogTitle>
				<DialogDescription>
					Cetakan bulan ini yang tersimpan akan dihapus. Yang sudah dicetak di
					kertas tidak berlaku lagi. Setelah datanya diperbaiki, tutup bulan ini
					lagi dan minta tanda tangan yang baru.
				</DialogDescription>
			</DialogHeader>
			{reopen.isError ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{actionMessage(reopen.error)}
				</p>
			) : null}
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={reopen.isPending}
					onClick={onClose}
				>
					Batal
				</Button>
				<Button
					type="button"
					disabled={reopen.isPending}
					onClick={() => reopen.mutate()}
				>
					{reopen.isPending ? "Membuka…" : "Buka lagi"}
				</Button>
			</DialogFooter>
		</>
	);
}
