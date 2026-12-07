import { type ReactNode, useState } from "react";
import { toast } from "sonner";
import type { AmountsForm } from "@/admin/amounts-form";
import { useSudo } from "@/admin/sudo";
import { SudoCancelled } from "@/admin/sudo-retry";
import { ApiError, errorCode } from "@/api/fetcher";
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

export const NEW_VERSION = "baru";

export function SaveBar({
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
export function reportFailure(
	error: unknown,
	form: AmountsForm,
	setDate?: (m: string) => void,
) {
	const code = errorCode(error);
	if (code === "stale_write") return;
	const problem = error instanceof ApiError ? error.problem : null;
	form.show(problem?.errors ?? undefined);
	const dateError = problem?.errors?.find(
		(item) => item.field === "adopted_on",
	);
	if (dateError) setDate?.(messageFor(dateError.code));
	toast.error(messageFor(code ?? "internal_error"));
}

export function ConfirmDeleteDialog({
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

// The delete flow of a Sudo-protected record: the confirm dialog's state and
// the request run through Sudo Mode. A cancelled Sudo dialog stays quiet.
export function useSudoDelete(opts: {
	remove: () => Promise<unknown>;
	success: string;
	done: () => void;
}) {
	const sudo = useSudo();
	const [open, setOpen] = useState(false);

	async function confirm() {
		try {
			await sudo(opts.remove);
			setOpen(false);
			toast.success(opts.success);
			opts.done();
		} catch (error) {
			if (error instanceof SudoCancelled) return;
			setOpen(false);
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		}
	}

	return { open, setOpen, confirm };
}
