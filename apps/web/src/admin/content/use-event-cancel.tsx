import { useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { toast } from "sonner";
import type { ExtraActions } from "@/admin/content/content-actions";
import { errorCode } from "@/api/fetcher";
import { getListContentQueryKey } from "@/api/generated/content/content";
import {
	useCancelEvent,
	useReinstateEvent,
} from "@/api/generated/events/events";
import type { ContentSummary, Event } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { messageFor } from "@/lib/errors";

const NOTE_MAX = 200;

// "Tandai dibatalkan" (with an optional note, behind a dialog) and "Jadikan
// aktif lagi" for a Published Event, in the list's row menu and the editor's
// bar (D-26). `onDone` takes the Event the server answers with.
export function useEventCancel(onDone?: (event: Event) => void): ExtraActions {
	const queryClient = useQueryClient();
	const cancel = useCancelEvent();
	const reinstate = useReinstateEvent();
	const [target, setTarget] = useState<ContentSummary | null>(null);
	const [note, setNote] = useState("");
	const [error, setError] = useState<string | null>(null);

	async function finish(event: Event, message: string) {
		toast.success(message);
		await queryClient.invalidateQueries({ queryKey: getListContentQueryKey() });
		onDone?.(event);
	}

	async function confirmCancel(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		event.stopPropagation();
		if (!target) return;
		setError(null);
		try {
			const result = await cancel.mutateAsync({
				id: target.id,
				data: { note: note.trim() || null, updated_at: target.updated_at },
			});
			setTarget(null);
			await finish(result, "Agenda dibatalkan.");
		} catch (cause) {
			setError(messageFor(errorCode(cause) ?? "internal_error"));
		}
	}

	async function reinstateOne(summary: ContentSummary) {
		try {
			const result = await reinstate.mutateAsync({
				id: summary.id,
				data: { updated_at: summary.updated_at },
			});
			await finish(result, "Agenda aktif lagi.");
		} catch (cause) {
			toast.error(messageFor(errorCode(cause) ?? "internal_error"));
			await queryClient.invalidateQueries({
				queryKey: getListContentQueryKey(),
			});
		}
	}

	return {
		actionsFor: (summary) => {
			if (summary.status !== "published" || !summary.can_edit) return [];
			return summary.cancelled
				? [
						{
							label: "Jadikan aktif lagi",
							run: () => void reinstateOne(summary),
						},
					]
				: [
						{
							label: "Tandai dibatalkan",
							run: () => {
								setNote("");
								setError(null);
								setTarget(summary);
							},
						},
					];
		},
		dialog: (
			<Dialog
				open={target !== null}
				onOpenChange={(open) => !open && !cancel.isPending && setTarget(null)}
			>
				<DialogContent>
					<form onSubmit={confirmCancel} className="grid gap-4">
						<DialogHeader>
							<DialogTitle>Tandai {target?.title} dibatalkan?</DialogTitle>
							<DialogDescription>
								Agenda tetap tampil di situs dengan tanda dibatalkan. Agenda
								dapat dijadikan aktif lagi kapan saja.
							</DialogDescription>
						</DialogHeader>
						<Field data-invalid={error ? true : undefined}>
							<FieldLabel htmlFor="event-cancel-note">
								Catatan pembatalan
							</FieldLabel>
							<Input
								id="event-cancel-note"
								maxLength={NOTE_MAX}
								autoComplete="off"
								value={note}
								aria-invalid={error ? true : undefined}
								onChange={(event) => setNote(event.target.value)}
							/>
							{error ? (
								<p role="alert" className="text-sm/relaxed text-destructive">
									{error}
								</p>
							) : null}
						</Field>
						<DialogFooter>
							<Button
								type="button"
								variant="outline"
								disabled={cancel.isPending}
								onClick={() => setTarget(null)}
							>
								Kembali
							</Button>
							<Button
								type="submit"
								variant="destructive"
								disabled={cancel.isPending}
							>
								{cancel.isPending ? "Menyimpan…" : "Tandai dibatalkan"}
							</Button>
						</DialogFooter>
					</form>
				</DialogContent>
			</Dialog>
		),
	};
}
