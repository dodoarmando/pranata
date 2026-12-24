import { useState } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/admin/government/error-message";
import type { LandmarkCategory } from "@/api/generated/model";
import {
	useCreateLandmark,
	useUpdateLandmark,
} from "@/api/generated/village-map/village-map";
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
import { CATEGORY_LABELS } from "@/lib/landmark-labels";
import { parseCoordinate } from "@/lib/measures";

/** What the dialog edits. It lives in the screen, so it survives "Pilih di peta". */
export interface LandmarkDraft {
	/** `null` while adding. */
	id: string | null;
	name: string;
	category: LandmarkCategory;
	latitude: string;
	longitude: string;
}

export const EMPTY_DRAFT: LandmarkDraft = {
	id: null,
	name: "",
	category: "other",
	latitude: "",
	longitude: "",
};

const CATEGORY_ITEMS = Object.entries(CATEGORY_LABELS).map(
	([value, label]) => ({ value: value as LandmarkCategory, label }),
);

const COORDINATE_COPY =
	"Isi lintang dan bujur dengan angka desimal, mis. -6,2088 dan 106,8456.";

export function LandmarkDialog({
	draft,
	open,
	onChange,
	onPickOnMap,
	onClose,
	onSaved,
}: Readonly<{
	draft: LandmarkDraft | null;
	/** False while the Administrator is choosing the point on the map. */
	open: boolean;
	onChange: (patch: Partial<LandmarkDraft>) => void;
	onPickOnMap: () => void;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	return (
		<Dialog
			open={draft !== null && open}
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
		>
			<DialogContent>
				{draft ? (
					<LandmarkForm
						draft={draft}
						onChange={onChange}
						onPickOnMap={onPickOnMap}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function LandmarkForm({
	draft,
	onChange,
	onPickOnMap,
	onClose,
	onSaved,
}: Readonly<{
	draft: LandmarkDraft;
	onChange: (patch: Partial<LandmarkDraft>) => void;
	onPickOnMap: () => void;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const create = useCreateLandmark();
	const update = useUpdateLandmark();
	const [error, setError] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	const name = draft.name.trim();
	const latitude = parseCoordinate(draft.latitude);
	const longitude = parseCoordinate(draft.longitude);
	const incomplete = name === "";

	async function save() {
		if (incomplete || pending) return;
		if (latitude === null || longitude === null) {
			setError(COORDINATE_COPY);
			return;
		}
		setError(null);
		const data = { name, category: draft.category, latitude, longitude };
		try {
			if (draft.id) await update.mutateAsync({ id: draft.id, data });
			else await create.mutateAsync({ data });
			toast.success("Titik penting disimpan.");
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
				<DialogTitle>
					{draft.id ? "Ubah titik penting" : "Tambah titik penting"}
				</DialogTitle>
				<DialogDescription>
					Tempat yang tampil di peta situs, mis. sekolah atau puskesmas.
				</DialogDescription>
			</DialogHeader>
			<Field>
				<FieldLabel htmlFor="landmark-name">Nama</FieldLabel>
				<Input
					id="landmark-name"
					autoComplete="off"
					maxLength={100}
					value={draft.name}
					onChange={(event) => onChange({ name: event.target.value })}
				/>
			</Field>
			<Field>
				<FieldLabel htmlFor="landmark-category">Kategori</FieldLabel>
				<Select
					items={CATEGORY_ITEMS}
					value={draft.category}
					onValueChange={(value) =>
						onChange({ category: value ?? draft.category })
					}
				>
					<SelectTrigger id="landmark-category" className="w-full">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						{CATEGORY_ITEMS.map((item) => (
							<SelectItem key={item.value} value={item.value}>
								{item.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			</Field>
			<div className="grid grid-cols-2 gap-3">
				<Field>
					<FieldLabel htmlFor="landmark-latitude">Lintang</FieldLabel>
					<Input
						id="landmark-latitude"
						autoComplete="off"
						value={draft.latitude}
						onChange={(event) => onChange({ latitude: event.target.value })}
					/>
				</Field>
				<Field>
					<FieldLabel htmlFor="landmark-longitude">Bujur</FieldLabel>
					<Input
						id="landmark-longitude"
						autoComplete="off"
						value={draft.longitude}
						onChange={(event) => onChange({ longitude: event.target.value })}
					/>
				</Field>
			</div>
			<div>
				<Button type="button" variant="outline" onClick={onPickOnMap}>
					Pilih di peta
				</Button>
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
				<Button type="submit" disabled={incomplete || pending}>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
