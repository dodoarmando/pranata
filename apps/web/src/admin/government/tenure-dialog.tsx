import { useState } from "react";
import {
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
import { OfficialDialog } from "./official-dialog";

export type TenureTarget =
	| { kind: "create" }
	| { kind: "edit"; tenure: TenureDetail }
	| { kind: "end"; tenure: TenureDetail };

const NEW_OFFICIAL = "__new__";

const KIND_ITEMS = (Object.keys(TENURE_KIND_LABELS) as TenureKind[]).map(
	(value) => ({ value, label: TENURE_KIND_LABELS[value] }),
);

export function TenureDialog({
	target,
	positions,
	officials,
	today,
	onClose,
	onSaved,
}: Readonly<{
	target: TenureTarget | null;
	/** Active Positions. */
	positions: PositionDetail[];
	/** Active Officials. */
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
			<DialogContent>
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
	officials,
	today,
	onClose,
	onSaved,
}: Readonly<{
	tenure: TenureDetail | null;
	positions: PositionDetail[];
	officials: OfficialSummary[];
	today: string;
	onClose: () => void;
	onSaved: () => void | Promise<void>;
}>) {
	const create = useCreateTenure();
	const update = useUpdateTenure();
	const [positionId, setPositionId] = useState("");
	const [officialId, setOfficialId] = useState("");
	const [kind, setKind] = useState<TenureKind>(tenure?.kind ?? "definitive");
	const [startsOn, setStartsOn] = useState(tenure?.starts_on ?? today);
	const [endsOn, setEndsOn] = useState(tenure?.ends_on ?? "");
	const [decree, setDecree] = useState(tenure?.decree_number ?? "");
	const [addingOfficial, setAddingOfficial] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const pending = create.isPending || update.isPending;
	// A running Tenure ends through "Akhiri masa jabatan", not here.
	const endEditable = tenure === null || tenure.ends_on != null;
	// An ended Tenure whose end date is empty runs again once saved, whether
	// "Kosongkan tanggal selesai" or the keyboard emptied it.
	const reopen = tenure !== null && endEditable && endsOn === "";
	const incomplete =
		startsOn === "" ||
		(tenure === null && (positionId === "" || officialId === ""));

	const positionItems = positions.map((p) => ({
		value: p.id,
		label: p.current
			? `${p.title} · dipegang ${p.current.official.name}`
			: p.title,
	}));
	const officialItems = [
		...officials.map((o) => ({ value: o.id, label: o.name })),
		{ value: NEW_OFFICIAL, label: "Tambah perangkat desa baru…" },
	];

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
				await create.mutateAsync({
					data: {
						position_id: positionId,
						official_id: officialId,
						kind,
						starts_on: startsOn,
						ends_on: endsOn === "" ? null : endsOn,
						decree_number: decreeNumber === "" ? null : decreeNumber,
					},
				});
			}
			await onSaved();
			onClose();
		} catch (failure) {
			setError(errorMessage(failure));
		}
	}

	return (
		<>
			<form
				className="grid gap-4"
				onSubmit={(event) => {
					event.preventDefault();
					void save();
				}}
			>
				<DialogHeader>
					<DialogTitle>
						{tenure ? "Ubah masa jabatan" : "Catat masa jabatan"}
					</DialogTitle>
					<DialogDescription>
						{tenure
							? `${tenure.official.name} · ${tenure.position.title}`
							: "Masa jabatan disimpan sebagai riwayat dan tidak pernah dihapus."}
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
								onValueChange={(value) => {
									if (value === NEW_OFFICIAL) setAddingOfficial(true);
									else setOfficialId(value ?? "");
								}}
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
				<DialogFooter>
					<Button type="button" variant="outline" onClick={onClose}>
						Batal
					</Button>
					<Button type="submit" disabled={incomplete || pending}>
						{pending ? "Menyimpan…" : "Simpan"}
					</Button>
				</DialogFooter>
			</form>
			<OfficialDialog
				target={addingOfficial ? { kind: "create" } : null}
				onClose={() => setAddingOfficial(false)}
				onSaved={async (official) => {
					await onSaved();
					setOfficialId(official.id);
				}}
			/>
		</>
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
