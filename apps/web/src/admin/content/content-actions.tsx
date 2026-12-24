import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useState } from "react";
import { toast } from "sonner";
import { SAVE_TOAST } from "@/admin/content/use-content-editor";
import { useSudo } from "@/admin/sudo";
import { SudoCancelled } from "@/admin/sudo-retry";
import { errorCode } from "@/api/fetcher";
import {
	getListContentQueryKey,
	useDeleteContent,
	usePublishContent,
	useSubmitContent,
	useUnpublishContent,
	useWithdrawContent,
} from "@/api/generated/content/content";
import type { ContentSummary } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { type Action, KIND_LABELS } from "@/lib/content-labels";
import { messageFor } from "@/lib/errors";

// An action of one kind that the workflow does not know (an Event's
// cancellation), offered in the list's row menu and the editor's bar. `dialog`
// is whatever it opens, rendered once by the screen.
export interface ExtraActions {
	actionsFor: (summary: ContentSummary) => { label: string; run: () => void }[];
	dialog: ReactNode;
}

export type Transition = "submit" | "withdraw" | "publish" | "unpublish";

// The actions that move an item between statuses, as opposed to saving it or
// deleting it.
export function isTransition(action: Action): action is Transition {
	return action !== "save" && action !== "delete";
}

// The label of every button and menu item of the workflow.
export const ACTION_LABELS: Record<Action, string> = {
	save: "Simpan",
	submit: "Ajukan",
	publish: "Terbitkan",
	withdraw: "Tarik kembali",
	unpublish: "Tarik dari situs",
	delete: "Hapus",
};

function done(transition: Transition, kind: string): string {
	switch (transition) {
		case "submit":
			return `${kind} diajukan.`;
		case "withdraw":
			return `${kind} ditarik kembali menjadi draf.`;
		case "publish":
			return `${kind} diterbitkan.`;
		case "unpublish":
			return `${kind} ditarik dari situs dan kembali menjadi draf.`;
	}
}

// What the list's row menu and the editor's publication bar both do with an
// item: the four moves between statuses, and deleting behind a confirmation
// (a Published item also behind Sudo Mode, D-31). Every success refreshes the
// admin lists and reports the new state through `onChanged` / `onDeleted`.
export function useContentActions(opts: {
	onChanged?: (summary: ContentSummary) => void;
	onDeleted?: (summary: ContentSummary) => void;
}): {
	busy: boolean;
	transition: (
		move: Transition,
		summary: ContentSummary,
		token?: string,
		// Whether this press also created the item, as a Draft.
		created?: boolean,
	) => Promise<boolean>;
	askDelete: (summary: ContentSummary) => void;
	dialog: ReactNode;
} {
	const { onChanged, onDeleted } = opts;
	const queryClient = useQueryClient();
	const sudo = useSudo();
	const submit = useSubmitContent();
	const withdraw = useWithdrawContent();
	const publish = usePublishContent();
	const unpublish = useUnpublishContent();
	const remove = useDeleteContent();
	const [busy, setBusy] = useState(false);
	const [deleting, setDeleting] = useState<ContentSummary | null>(null);

	const refreshLists = useCallback(
		() => queryClient.invalidateQueries({ queryKey: getListContentQueryKey() }),
		[queryClient],
	);

	// `token` is the item's `updated_at` when it is newer than the summary's,
	// as right after the editor saved it.
	async function transition(
		move: Transition,
		summary: ContentSummary,
		token: string = summary.updated_at,
		created = false,
	): Promise<boolean> {
		const mutation = { submit, withdraw, publish, unpublish }[move];
		setBusy(true);
		try {
			const next = await mutation.mutateAsync({
				id: summary.id,
				data: { updated_at: token },
			});
			toast.success(done(move, KIND_LABELS[summary.kind]), {
				id: SAVE_TOAST,
			});
			await refreshLists();
			onChanged?.(next);
			return true;
		} catch (error) {
			const reason = messageFor(errorCode(error) ?? "internal_error");
			toast.error(
				created
					? `Disimpan sebagai draf, belum ${move === "publish" ? "terbit" : "diajukan"}.`
					: reason,
				{ id: SAVE_TOAST, description: created ? reason : undefined },
			);
			await refreshLists();
			return false;
		} finally {
			setBusy(false);
		}
	}

	async function confirmDelete(summary: ContentSummary) {
		setBusy(true);
		try {
			await sudo(() => remove.mutateAsync({ id: summary.id }));
			setDeleting(null);
			toast.success(`${KIND_LABELS[summary.kind]} dihapus.`);
			await refreshLists();
			onDeleted?.(summary);
		} catch (error) {
			// The User closed the Sudo dialog: nothing failed.
			if (error instanceof SudoCancelled) return;
			setDeleting(null);
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		} finally {
			setBusy(false);
		}
	}

	return {
		busy,
		transition,
		askDelete: setDeleting,
		dialog: (
			<Dialog
				open={deleting !== null}
				onOpenChange={(open) => !open && !busy && setDeleting(null)}
			>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>Hapus {deleting?.title}?</DialogTitle>
						<DialogDescription>
							{deleting?.status === "published"
								? "Yang sudah terbit ikut hilang dari situs. Penghapusan ini tidak dapat dibatalkan."
								: "Penghapusan ini tidak dapat dibatalkan."}
						</DialogDescription>
					</DialogHeader>
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							disabled={busy}
							onClick={() => setDeleting(null)}
						>
							Batal
						</Button>
						<Button
							type="button"
							variant="destructive"
							disabled={busy}
							onClick={() => deleting && void confirmDelete(deleting)}
						>
							Hapus
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		),
	};
}
