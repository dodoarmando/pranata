import { useState } from "react";
import { toast } from "sonner";
import { SaveButton } from "@/admin/page";
import {
	useCreateOfficial,
	useUpdateOfficial,
} from "@/api/generated/government/government";
import type { OfficialSummary } from "@/api/generated/model";
import { ImageUpload } from "@/components/image-upload";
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
import { pickVariant } from "@/lib/media";
import { errorMessage } from "./error-message";

export type OfficialTarget =
	| { kind: "create" }
	| { kind: "edit"; official: OfficialSummary };

export function OfficialDialog({
	target,
	onClose,
	onSaved,
}: Readonly<{
	target: OfficialTarget | null;
	onClose: () => void;
	onSaved: (official: OfficialSummary) => void | Promise<void>;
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
					<OfficialForm
						// A fresh form for every Official, so nothing carries over.
						key={target.kind === "edit" ? target.official.id : "create"}
						target={target}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function OfficialForm({
	target,
	onClose,
	onSaved,
}: Readonly<{
	target: OfficialTarget;
	onClose: () => void;
	onSaved: (official: OfficialSummary) => void | Promise<void>;
}>) {
	const official = target.kind === "edit" ? target.official : null;
	const create = useCreateOfficial();
	const update = useUpdateOfficial();
	const [name, setName] = useState(official?.name ?? "");
	const [nipd, setNipd] = useState(official?.nipd ?? "");
	// The id of the photo to keep; an upload replaces it, "Hapus foto" clears it.
	const [photoId, setPhotoId] = useState<string | null>(
		official?.photo?.id ?? null,
	);
	const [error, setError] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	const empty = name.trim() === "";

	async function save() {
		if (empty || pending) return;
		setError(null);
		const data = {
			name: name.trim(),
			nipd: nipd.trim() === "" ? null : nipd.trim(),
			photo_asset_id: photoId,
		};
		try {
			const saved = official
				? await update.mutateAsync({ id: official.id, data })
				: await create.mutateAsync({ data });
			toast.success("Data perangkat disimpan.");
			await onSaved(saved);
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
				<DialogTitle>
					{official ? "Ubah perangkat desa" : "Tambah perangkat desa"}
				</DialogTitle>
				<DialogDescription>
					Nama dan foto tampil di halaman Pemerintahan situs.
				</DialogDescription>
			</DialogHeader>
			<Field>
				<FieldLabel htmlFor="official-name">Nama lengkap</FieldLabel>
				<Input
					id="official-name"
					autoComplete="off"
					value={name}
					onChange={(e) => setName(e.target.value)}
				/>
			</Field>
			<Field>
				<FieldLabel htmlFor="official-nipd">NIPD (bila ada)</FieldLabel>
				<Input
					id="official-nipd"
					autoComplete="off"
					value={nipd}
					onChange={(e) => setNipd(e.target.value)}
				/>
			</Field>
			<div className="grid gap-2">
				<span className="text-sm/relaxed font-medium">Foto</span>
				{photoId && !official?.photo?.id ? (
					<p className="text-sm/relaxed text-muted-foreground">
						Foto siap disimpan.
					</p>
				) : null}
				{photoId && official?.photo?.id === photoId ? (
					<div className="flex items-center gap-3">
						<img
							src={pickVariant(official.photo.variants, 160)?.url}
							alt={`Foto ${official.name} saat ini`}
							className="h-20 w-16 rounded-md object-cover"
						/>
						<Button
							type="button"
							variant="outline"
							size="sm"
							onClick={() => setPhotoId(null)}
						>
							Hapus foto
						</Button>
					</div>
				) : null}
				<ImageUpload
					multiple={false}
					label={photoId ? "Ganti foto" : "Pilih foto"}
					onUploaded={(asset) => setPhotoId(asset.id)}
				/>
			</div>
			{error ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<SaveButton pending={pending} disabled={empty} />
			</DialogFooter>
		</form>
	);
}
