import { useState } from "react";
import { toast } from "sonner";
import {
	useCreatePosition,
	useUpdatePosition,
} from "@/api/generated/government/government";
import type { HamletRef, PositionDetail } from "@/api/generated/model";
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
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { headTitle } from "@/lib/region-labels";
import { errorMessage } from "./error-message";

export type PositionTarget =
	| { kind: "create" }
	| { kind: "rename"; position: PositionDetail };

const OTHER = "other";
const HAMLET_HEAD = "hamlet_head";

export function PositionDialog({
	target,
	term,
	freeHamlets,
	onClose,
	onSaved,
}: Readonly<{
	target: PositionTarget | null;
	term: string;
	/** Active Hamlets that have no head Position yet. */
	freeHamlets: HamletRef[];
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	return (
		<Dialog
			open={target !== null}
			onOpenChange={(open) => {
				if (!open) onClose();
			}}
		>
			<DialogContent>
				{target ? (
					<PositionForm
						key={target.kind === "rename" ? target.position.id : "create"}
						target={target}
						term={term}
						freeHamlets={freeHamlets}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function PositionForm({
	target,
	term,
	freeHamlets,
	onClose,
	onSaved,
}: Readonly<{
	target: PositionTarget;
	term: string;
	freeHamlets: HamletRef[];
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const renaming = target.kind === "rename" ? target.position : null;
	const create = useCreatePosition();
	const update = useUpdatePosition();
	const [kind, setKind] = useState(OTHER);
	const [hamletId, setHamletId] = useState("");
	const [name, setName] = useState(renaming?.name ?? "");
	const [error, setError] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	const isHead = !renaming && kind === HAMLET_HEAD;
	const incomplete = isHead ? hamletId === "" : name.trim() === "";

	const kindItems = [
		{ value: OTHER, label: "Jabatan lain" },
		{ value: HAMLET_HEAD, label: headTitle(term) },
	];
	const hamletItems = freeHamlets.map((h) => ({
		value: h.id,
		label: `${term} ${h.name}`,
	}));

	async function save() {
		if (incomplete || pending) return;
		setError(null);
		try {
			if (renaming) {
				await update.mutateAsync({
					id: renaming.id,
					data: { name: name.trim() },
				});
			} else if (isHead) {
				await create.mutateAsync({
					data: { kind: "hamlet_head", hamlet_id: hamletId },
				});
			} else {
				await create.mutateAsync({
					data: { kind: "other", name: name.trim() },
				});
			}
			toast.success("Jabatan disimpan.");
			await onSaved();
			onClose();
		} catch (failure) {
			setError(errorMessage(failure));
		}
	}

	return (
		<form
			className="grid gap-4"
			onSubmit={(event) => {
				event.preventDefault();
				void save();
			}}
		>
			<DialogHeader>
				<DialogTitle>{renaming ? "Ubah nama" : "Tambah jabatan"}</DialogTitle>
				<DialogDescription>
					{renaming
						? renaming.title
						: "Jabatan yang sudah dipakai tidak dihapus, hanya dinonaktifkan."}
				</DialogDescription>
			</DialogHeader>
			{renaming ? null : (
				<Field>
					<FieldLabel htmlFor="position-kind">Jenis jabatan</FieldLabel>
					<Select
						items={kindItems}
						value={kind}
						onValueChange={(value) => setKind(value ?? OTHER)}
					>
						<SelectTrigger id="position-kind" className="w-full">
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{kindItems.map((item) => (
								<SelectItem key={item.value} value={item.value}>
									{item.label}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</Field>
			)}
			{isHead ? (
				<Field>
					<FieldLabel htmlFor="position-hamlet">{term}</FieldLabel>
					<Select
						items={hamletItems}
						value={hamletId === "" ? null : hamletId}
						onValueChange={(value) => setHamletId(value ?? "")}
					>
						<SelectTrigger id="position-hamlet" className="w-full">
							<SelectValue
								placeholder={
									hamletItems.length === 0
										? `Semua ${term} sudah punya jabatan kepala`
										: `Pilih ${term}`
								}
							/>
						</SelectTrigger>
						<SelectContent>
							{hamletItems.map((item) => (
								<SelectItem key={item.value} value={item.value}>
									{item.label}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</Field>
			) : (
				<Field>
					<FieldLabel htmlFor="position-name">Nama jabatan</FieldLabel>
					<Input
						id="position-name"
						autoComplete="off"
						value={name}
						onChange={(e) => setName(e.target.value)}
					/>
				</Field>
			)}
			{error ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button type="submit" disabled={incomplete || pending}>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
