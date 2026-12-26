import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";

/** Asks before a member's row goes: a wrong press must not cost a typed one. */
export function RemoveDialog({
	name,
	saved,
	onCancel,
	onRemove,
}: Readonly<{
	// Whose row it is; `null` while nothing is asked.
	name: string | null;
	// Whether the member is recorded already, and not only typed.
	saved: boolean;
	onCancel: () => void;
	onRemove: () => void;
}>) {
	return (
		<Dialog open={name !== null} onOpenChange={(open) => !open && onCancel()}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Hapus {name}?</DialogTitle>
					<DialogDescription>
						{saved
							? "Orang ini dihapus dari data penduduk saat keluarga disimpan."
							: "Isian di baris ini hilang."}
					</DialogDescription>
				</DialogHeader>
				<DialogFooter>
					<Button type="button" variant="outline" onClick={onCancel}>
						Batal
					</Button>
					<Button type="button" variant="destructive" onClick={onRemove}>
						Hapus
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
