import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";

// What becomes of the person when the form is saved without the row.
const EFFECTS = {
	typed: "Isian di baris ini hilang.",
	recorded: "Orang ini dihapus dari data penduduk saat keluarga disimpan.",
	elsewhere: "Orang ini tetap tercatat di keluarganya yang lain.",
};

export type RemoveEffect = keyof typeof EFFECTS;

/** Asks before a member's row goes: a wrong press must not cost a typed one. */
export function RemoveDialog({
	name,
	effect,
	onCancel,
	onRemove,
}: Readonly<{
	// Whose row it is; `null` while nothing is asked.
	name: string | null;
	effect: RemoveEffect;
	onCancel: () => void;
	onRemove: () => void;
}>) {
	return (
		<Dialog open={name !== null} onOpenChange={(open) => !open && onCancel()}>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Hapus {name}?</DialogTitle>
					<DialogDescription>{EFFECTS[effect]}</DialogDescription>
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
