import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import { toast } from "sonner";
import { actionMessage } from "@/admin/government/error-message";
import { headOf } from "@/admin/population/facts";
import { refreshPopulation } from "@/admin/population/forget";
import { errorCode } from "@/api/fetcher";
import type { FamilyDetail } from "@/api/generated/model";
import {
	deleteFamily,
	getGetFamilyQueryKey,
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

const TIMEOUT_MS = 30_000;

/** Asks before a Family goes with everyone in it, which ends with the lock. */
export function DeleteDialog({
	family,
	open,
	onClose,
}: Readonly<{ family: FamilyDetail; open: boolean; onClose: () => void }>) {
	return (
		<Dialog open={open} onOpenChange={(next) => !next && onClose()}>
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto">
				<DeleteForm family={family} onClose={onClose} />
			</DialogContent>
		</Dialog>
	);
}

function DeleteForm({
	family,
	onClose,
}: Readonly<{ family: FamilyDetail; onClose: () => void }>) {
	const client = useQueryClient();
	const navigate = useNavigate();
	// What the User decided on. The page is read again behind the dialog, and
	// whoever a colleague adds must not go unseen.
	const [opened] = useState(family.updated_at);
	const remove = useMutation({
		mutationFn: async () => {
			try {
				await deleteFamily(
					family.id,
					{ updated_at: family.updated_at },
					{ signal: AbortSignal.timeout(TIMEOUT_MS) },
				);
			} catch (error) {
				// Gone already, also when an earlier answer was lost.
				if (errorCode(error) !== "family_not_found") throw error;
			}
		},
		networkMode: "always",
		gcTime: 0,
		onSuccess: async () => {
			toast.success("Keluarga dihapus.");
			await navigate({ to: "/admin/kependudukan/keluarga" });
			// Nobody asks for it any more, and an answer would be a 404.
			client.removeQueries({ queryKey: getGetFamilyQueryKey(family.id) });
			refreshPopulation(client);
		},
		onError: async (error) => {
			// The button waits until the dialog shows who is there now.
			if (errorCode(error) === "stale_write") {
				await client.refetchQueries({
					queryKey: getGetFamilyQueryKey(family.id),
				});
			}
		},
	});
	const head = headOf(family);
	const { members } = family;
	const hasChanged =
		family.updated_at !== opened || errorCode(remove.error) === "stale_write";
	return (
		<>
			<DialogHeader>
				<DialogTitle className="pr-8">
					{head ? `Hapus keluarga ${head}?` : "Hapus keluarga ini?"}
				</DialogTitle>
				<DialogDescription>
					{members.length === 1
						? "Satu orang di dalamnya"
						: `${members.length} orang di dalamnya`}{" "}
					ikut dihapus dari data penduduk:{" "}
					{members.map(({ name }) => name).join(", ")}. Tidak dapat
					dikembalikan.
				</DialogDescription>
			</DialogHeader>
			{hasChanged ? (
				<p role="alert" className="text-sm/relaxed text-warning">
					Data keluarga ini baru saja diubah orang lain. Periksa lagi siapa yang
					ikut dihapus.
				</p>
			) : null}
			{/* A later press can fail for another reason, which the warning above
			    does not tell. */}
			{remove.isError && errorCode(remove.error) !== "stale_write" ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{actionMessage(remove.error)}
				</p>
			) : null}
			<DialogFooter>
				<Button
					type="button"
					variant="outline"
					disabled={remove.isPending}
					onClick={onClose}
				>
					Batal
				</Button>
				<Button
					type="button"
					variant="destructive"
					disabled={remove.isPending || remove.isSuccess}
					onClick={() => remove.mutate()}
				>
					{remove.isPending ? "Menghapus…" : "Hapus keluarga"}
				</Button>
			</DialogFooter>
		</>
	);
}
