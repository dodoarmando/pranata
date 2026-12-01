import { type ReactNode, useCallback, useState } from "react";
import { toast } from "sonner";
import { errorCode } from "@/api/fetcher";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { messageFor } from "@/lib/errors";

// What to do when a save is refused with `stale_write`: somebody else saved
// first. The editor keeps its own edits until the user chooses.
//  - `refetch` reads what is live now, touching neither the form nor the cache;
//  - `discard` replaces the local edits with that data ("Muat versi terbaru");
//  - `resend` repeats the save with the fresh token ("Simpan perubahan saya").
export function useStaleWrite<T, R extends { updated_at: string }>(opts: {
	refetch: () => Promise<R>;
	resend: (token: string) => Promise<T>;
	discard: (latest: R) => void;
}): { dialog: ReactNode; onError: (error: unknown) => boolean } {
	const { refetch, resend, discard } = opts;
	const [open, setOpen] = useState(false);
	const [busy, setBusy] = useState(false);

	const onError = useCallback((error: unknown): boolean => {
		if (errorCode(error) !== "stale_write") return false;
		setOpen(true);
		return true;
	}, []);

	// A failed `resend` is reported by the caller's own save handling (toast
	// and field errors), so only a failed refetch is reported here.
	async function run(action: (latest: R) => Promise<unknown>) {
		setBusy(true);
		try {
			let latest: R;
			try {
				latest = await refetch();
			} catch (error) {
				setOpen(false);
				toast.error(messageFor(errorCode(error) ?? "internal_error"));
				return;
			}
			try {
				await action(latest);
				setOpen(false);
			} catch (error) {
				// A newer save can land while the dialog is open: stay and ask again.
				if (errorCode(error) !== "stale_write") setOpen(false);
			}
		} finally {
			setBusy(false);
		}
	}

	return {
		onError,
		dialog: (
			<StaleWriteDialog
				open={open}
				busy={busy}
				onOpenChange={setOpen}
				onLoadLatest={() => run(async (latest) => discard(latest))}
				onKeepMine={() => run((latest) => resend(latest.updated_at))}
			/>
		),
	};
}

export function StaleWriteDialog({
	open,
	busy,
	onOpenChange,
	onLoadLatest,
	onKeepMine,
}: Readonly<{
	open: boolean;
	busy: boolean;
	onOpenChange: (open: boolean) => void;
	onLoadLatest: () => void;
	onKeepMine: () => void;
}>) {
	return (
		<Dialog open={open} onOpenChange={(next) => !busy && onOpenChange(next)}>
			<DialogContent showCloseButton={false}>
				<DialogHeader>
					<DialogTitle>Data sudah diubah orang lain</DialogTitle>
					<DialogDescription>
						Sejak Anda membuka halaman ini, pengguna lain sudah menyimpan
						perubahan.
					</DialogDescription>
				</DialogHeader>
				<DialogFooter>
					<Button
						type="button"
						variant="outline"
						disabled={busy}
						onClick={onLoadLatest}
					>
						Muat versi terbaru
					</Button>
					<Button type="button" disabled={busy} onClick={onKeepMine}>
						Simpan perubahan saya
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
