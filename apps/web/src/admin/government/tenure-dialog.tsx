import { useState } from "react";
import { toast } from "sonner";
import { SaveButton } from "@/admin/page";
import {
	useCreateOfficial,
	useCreatePosition,
	useCreateTenure,
	useEndTenure,
	useUpdateTenure,
} from "@/api/generated/government/government";
import type {
	OfficialSummary,
	PositionDetail,
	TenureDetail,
	TenureKind,
} from "@/api/generated/model";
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { TENURE_KIND_LABELS } from "@/lib/tenure-labels";
import { errorMessage } from "./error-message";

export type TenureTarget =
	| { kind: "create" }
	| { kind: "edit"; tenure: TenureDetail }
	| { kind: "end"; tenure: TenureDetail };

const NEW_OFFICIAL = "__new__";
// A position the village has not recorded yet, by its usual name (Permendagri
// 84/2015); saving records it on the way.
const PRESET = "preset:";
const USUAL_POSITIONS = [
	"Sekretaris Desa",
	"Kaur Tata Usaha dan Umum",
	"Kaur Keuangan",
	"Kaur Perencanaan",
	"Kasi Pemerintahan",
	"Kasi Kesejahteraan",
	"Kasi Pelayanan",
];

const KIND_ITEMS = (Object.keys(TENURE_KIND_LABELS) as TenureKind[]).map(
	(value) => ({ value, label: TENURE_KIND_LABELS[value] }),
);

export function TenureDialog({
	target,
	positions,
	retired,
	officials,
	today,
	onClose,
	onSaved,
}: Readonly<{
	target: TenureTarget | null;
	/** Active Positions. */
	positions: PositionDetail[];
	/** Active Officials. */
	/** Titles of the Positions out of use, which cannot be recorded again. */
	retired: string[];
	officials: OfficialSummary[];
	today: string;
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
			<DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-md">
				{target?.kind === "end" ? (
					<EndForm
						key={target.tenure.id}
						tenure={target.tenure}
						today={today}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : target ? (
					<TenureForm
						key={target.kind === "edit" ? target.tenure.id : "create"}
						tenure={target.kind === "edit" ? target.tenure : null}
						positions={positions}
						retired={retired}
						officials={officials}
						today={today}
						onClose={onClose}
						onSaved={onSaved}
					/>
				) : null}
			</DialogContent>
		</Dialog>
	);
}

function TenureForm({
	tenure,
	positions,
	retired,
	officials,
	today,
	onClose,
	onSaved,
}: Readonly<{
	tenure: TenureDetail | null;
	positions: PositionDetail[];
	/** Titles of the Positions out of use, which cannot be recorded again. */
	retired: string[];
	officials: OfficialSummary[];
	today: string;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const create = useCreateTenure();
	const createPosition = useCreatePosition();
	const createOfficial = useCreateOfficial();
	const update = useUpdateTenure();
	const [positionId, setPositionId] = useState("");
	const [officialId, setOfficialId] = useState("");
	const [kind, setKind] = useState<TenureKind>(tenure?.kind ?? "definitive");
	const [startsOn, setStartsOn] = useState(tenure?.starts_on ?? today);
	const [endsOn, setEndsOn] = useState(tenure?.ends_on ?? "");
	const [decree, setDecree] = useState(tenure?.decree_number ?? "");
	// The person who is not in the list yet.
	const [name, setName] = useState("");
	const [photo, setPhoto] = useState<string | null>(null);
	const isNew = officialId === NEW_OFFICIAL;
	const [error, setError] = useState<string | null>(null);
	const pending =
		create.isPending ||
		update.isPending ||
		createPosition.isPending ||
		createOfficial.isPending;
	// A running Tenure ends through "Akhiri masa jabatan", not here.
	const endEditable = tenure === null || tenure.ends_on != null;
	// An ended Tenure whose end date is empty runs again once saved, whether
	// "Kosongkan tanggal selesai" or the keyboard emptied it.
	const reopen = tenure !== null && endEditable && endsOn === "";
	const incomplete =
		startsOn === "" ||
		(tenure === null &&
			(positionId === "" ||
				officialId === "" ||
				(isNew && name.trim() === "")));

	const recorded = new Set(
		[...positions.map((p) => p.title), ...retired].map((title) =>
			title.toLowerCase(),
		),
	);
	const positionItems = [
		...positions.map((p) => ({
			value: p.id,
			label: p.current
				? `${p.title} · dipegang ${p.current.official.name}`
				: p.title,
		})),
		...USUAL_POSITIONS.filter(
			(title) => !recorded.has(title.toLowerCase()),
		).map((title) => ({ value: PRESET + title, label: title })),
	];
	const officialItems = [
		{ value: NEW_OFFICIAL, label: "Orang baru…" },
		...officials.map((o) => ({ value: o.id, label: o.name })),
	];

	// Both keep what they recorded, so a second try after a refused tenure does
	// not record it twice.
	async function recordPosition(): Promise<string> {
		if (!positionId.startsWith(PRESET)) return positionId;
		const made = await createPosition.mutateAsync({
			data: { kind: "other", name: positionId.slice(PRESET.length) },
		});
		await onSaved();
		setPositionId(made.id);
		return made.id;
	}

	async function recordOfficial(): Promise<string> {
		if (!isNew) return officialId;
		const made = await createOfficial.mutateAsync({
			data: { name: name.trim(), nipd: null, photo_asset_id: photo },
		});
		await onSaved();
		setOfficialId(made.id);
		return made.id;
	}

	async function save() {
		if (incomplete || pending) return;
		setError(null);
		const decreeNumber = decree.trim();
		try {
			if (tenure) {
				await update.mutateAsync({
					id: tenure.id,
					data: {
						kind,
						starts_on: startsOn,
						...(reopen
							? { ends_on: null }
							: endEditable && endsOn !== ""
								? { ends_on: endsOn }
								: {}),
						decree_number: decreeNumber,
					},
				});
			} else {
				const position_id = await recordPosition();
				const official_id = await recordOfficial();
				await create.mutateAsync({
					data: {
						position_id,
						official_id,
						kind,
						starts_on: startsOn,
						ends_on: endsOn === "" ? null : endsOn,
						decree_number: decreeNumber === "" ? null : decreeNumber,
					},
				});
			}
			await onSaved();
			toast.success(
				tenure ? "Masa jabatan disimpan." : "Perangkat desa ditambahkan.",
			);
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
					{tenure ? "Ubah masa jabatan" : "Tambah perangkat"}
				</DialogTitle>
				<DialogDescription>
					{tenure
						? `${tenure.official.name} · ${tenure.position.title}`
						: "Siapa memegang jabatan apa, sejak kapan. Tampil di halaman Pemerintahan."}
				</DialogDescription>
			</DialogHeader>
			{tenure ? null : (
				<>
					<Field>
						<FieldLabel htmlFor="tenure-position">Jabatan</FieldLabel>
						<Select
							items={positionItems}
							value={positionId === "" ? null : positionId}
							onValueChange={(value) => setPositionId(value ?? "")}
						>
							<SelectTrigger id="tenure-position" className="w-full">
								<SelectValue placeholder="Pilih jabatan" />
							</SelectTrigger>
							<SelectContent>
								{positionItems.map((item) => (
									<SelectItem key={item.value} value={item.value}>
										{item.label}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
					</Field>
					<Field>
						<FieldLabel htmlFor="tenure-official">Perangkat desa</FieldLabel>
						<Select
							items={officialItems}
							value={officialId === "" ? null : officialId}
							onValueChange={(value) => setOfficialId(value ?? "")}
						>
							<SelectTrigger id="tenure-official" className="w-full">
								<SelectValue placeholder="Pilih perangkat desa" />
							</SelectTrigger>
							<SelectContent>
								{officialItems.map((item) => (
									<SelectItem key={item.value} value={item.value}>
										{item.label}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
					</Field>
					{isNew ? (
						<div className="grid gap-4 rounded-lg bg-muted p-3">
							<Field>
								<FieldLabel htmlFor="tenure-name">Nama lengkap</FieldLabel>
								<Input
									id="tenure-name"
									autoComplete="off"
									value={name}
									onChange={(e) => setName(e.target.value)}
								/>
							</Field>
							<div className="grid gap-2">
								<span className="font-medium">Foto (boleh menyusul)</span>
								<ImageUpload
									multiple={false}
									label={photo ? "Ganti foto" : "Pilih foto"}
									onUploaded={(asset) => setPhoto(asset.id)}
								/>
							</div>
						</div>
					) : null}
				</>
			)}
			<Field>
				<FieldLabel htmlFor="tenure-kind">Jenis</FieldLabel>
				<Select
					items={KIND_ITEMS}
					value={kind}
					onValueChange={(value) => setKind((value as TenureKind) ?? kind)}
				>
					<SelectTrigger id="tenure-kind" className="w-full">
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						{KIND_ITEMS.map((item) => (
							<SelectItem key={item.value} value={item.value}>
								{item.label}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			</Field>
			<div className="grid gap-4 sm:grid-cols-2">
				<Field>
					<FieldLabel htmlFor="tenure-starts">Mulai</FieldLabel>
					<Input
						id="tenure-starts"
						type="date"
						max={today}
						value={startsOn}
						onChange={(e) => setStartsOn(e.target.value)}
					/>
				</Field>
				{endEditable ? (
					<Field>
						<FieldLabel htmlFor="tenure-ends">
							{tenure ? "Selesai" : "Selesai (kosongkan bila masih menjabat)"}
						</FieldLabel>
						<Input
							id="tenure-ends"
							type="date"
							min={startsOn}
							max={today}
							value={endsOn}
							onChange={(e) => setEndsOn(e.target.value)}
						/>
						{tenure && endsOn !== "" ? (
							<Button
								type="button"
								variant="outline"
								size="sm"
								className="justify-self-start"
								onClick={() => setEndsOn("")}
							>
								Kosongkan tanggal selesai
							</Button>
						) : null}
						{reopen ? (
							<FieldDescription>
								Masa jabatan ini akan berjalan lagi setelah disimpan.
							</FieldDescription>
						) : null}
					</Field>
				) : null}
			</div>
			<Field>
				<FieldLabel htmlFor="tenure-decree">Nomor SK</FieldLabel>
				<Input
					id="tenure-decree"
					autoComplete="off"
					value={decree}
					onChange={(e) => setDecree(e.target.value)}
				/>
				<FieldDescription>Boleh dikosongkan.</FieldDescription>
			</Field>
			{error ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<DialogFooter className="sticky -bottom-4 -mx-4 -mb-4 border-t bg-popover px-4 py-3">
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<SaveButton pending={pending} disabled={incomplete} />
			</DialogFooter>
		</form>
	);
}

function EndForm({
	tenure,
	today,
	onClose,
	onSaved,
}: Readonly<{
	tenure: TenureDetail;
	today: string;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const end = useEndTenure();
	const [endsOn, setEndsOn] = useState(today);
	const [error, setError] = useState<string | null>(null);

	async function save() {
		if (endsOn === "" || end.isPending) return;
		setError(null);
		try {
			await end.mutateAsync({ id: tenure.id, data: { ends_on: endsOn } });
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
				<DialogTitle>Akhiri masa jabatan</DialogTitle>
				<DialogDescription>
					{tenure.official.name} · {tenure.position.title}. Catatannya pindah ke
					Riwayat.
				</DialogDescription>
			</DialogHeader>
			<Field>
				<FieldLabel htmlFor="tenure-end-date">Tanggal berakhir</FieldLabel>
				<Input
					id="tenure-end-date"
					type="date"
					min={tenure.starts_on}
					max={today}
					value={endsOn}
					onChange={(e) => setEndsOn(e.target.value)}
				/>
			</Field>
			{error ? (
				<p role="alert" className="text-sm/relaxed text-destructive">
					{error}
				</p>
			) : null}
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button type="submit" disabled={endsOn === "" || end.isPending}>
					{end.isPending ? "Menyimpan…" : "Akhiri"}
				</Button>
			</DialogFooter>
		</form>
	);
}
