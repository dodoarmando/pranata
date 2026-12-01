import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { MoreHorizontalIcon, PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { OrderButtons } from "@/admin/order-buttons";
import { RequirePermission } from "@/admin/require-permission";
import type { HamletNode, RwNode } from "@/api/generated/model";
import {
	getGetRegionTreeQueryKey,
	useCreateHamlet,
	useCreateRegionChild,
	useDeactivateRegionUnit,
	useDeleteRegionUnit,
	useGetRegionTree,
	useReactivateRegionUnit,
	useReorderHamlets,
	useUpdateRegionUnit,
} from "@/api/generated/region/region";
import { Badge, badgeVariants } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { messageFor } from "@/lib/errors";
import { hamletLabel, headTitle, unitNumber } from "@/lib/region-labels";
import { move } from "@/lib/reorder";

export const Route = createFileRoute("/admin/desa/wilayah")({
	head: () => ({ meta: [{ title: "Wilayah · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="village.manage">
			<RegionPage />
		</RequirePermission>
	),
});

// A unit the menu and dialogs act on. `name` is set for a Hamlet, `number` for
// an RW or RT.
interface Unit {
	id: string;
	kind: "Hamlet" | "RW" | "RT";
	label: string;
	name?: string;
	number?: number;
	isActive: boolean;
	hasChildren: boolean;
}

type Dialogue =
	| { type: "add-hamlet" }
	| { type: "rename"; unit: Unit }
	| { type: "add-child"; parentId: string; level: "RW" | "RT" }
	| { type: "renumber"; unit: Unit };

function hamletUnit(term: string, h: HamletNode): Unit {
	return {
		id: h.id,
		kind: "Hamlet",
		label: hamletLabel(term, h.name),
		name: h.name,
		isActive: h.is_active,
		hasChildren: h.rws.length + h.rts.length > 0,
	};
}

function rwUnit(rw: RwNode): Unit {
	return {
		id: rw.id,
		kind: "RW",
		label: `RW ${unitNumber(rw.number)}`,
		number: rw.number,
		isActive: rw.is_active,
		hasChildren: rw.rts.length > 0,
	};
}

function rtUnit(rt: { id: string; number: number; is_active: boolean }): Unit {
	return {
		id: rt.id,
		kind: "RT",
		label: `RT ${unitNumber(rt.number)}`,
		number: rt.number,
		isActive: rt.is_active,
		hasChildren: false,
	};
}

function errorCode(error: unknown): string {
	const code = (error as { messageCode?: unknown } | null)?.messageCode;
	return typeof code === "string" ? code : "internal_error";
}

function RegionPage() {
	const queryClient = useQueryClient();
	const tree = useGetRegionTree();
	const reorder = useReorderHamlets();
	const [dialogue, setDialogue] = useState<Dialogue | null>(null);

	if (tree.isError) {
		return (
			<p role="alert" className="text-destructive">
				{messageFor(errorCode(tree.error))}
			</p>
		);
	}
	if (!tree.data) {
		return (
			<div className="mx-auto flex max-w-3xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-48 w-full" />
			</div>
		);
	}

	const { hamlet_term: term, has_rw: hasRw, hamlets } = tree.data;
	const refresh = () =>
		queryClient.invalidateQueries({ queryKey: getGetRegionTreeQueryKey() });

	async function moveHamlet(from: number, to: number) {
		const ids = move(
			hamlets.map((h) => h.id),
			from,
			to,
		);
		try {
			await reorder.mutateAsync({ data: { ids } });
		} catch (error) {
			toast.error(messageFor(errorCode(error)));
		}
		await refresh();
	}

	return (
		<div className="mx-auto flex max-w-3xl flex-col gap-4">
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div>
					<h2 className="text-xl font-semibold">Wilayah</h2>
					<p className="text-sm text-muted-foreground">
						{term} → {hasRw ? "RW → " : ""}RT. Wilayah yang sudah dipakai tidak
						dihapus, hanya dinonaktifkan.
					</p>
				</div>
				<Button
					type="button"
					onClick={() => setDialogue({ type: "add-hamlet" })}
				>
					<PlusIcon aria-hidden="true" />
					Tambah {term}
				</Button>
			</div>

			{hamlets.length === 0 ? (
				<p className="rounded-lg border border-dashed p-6 text-center text-sm text-muted-foreground">
					Belum ada {term}. Mulai dengan menambah {term} pertama.
				</p>
			) : null}

			{hamlets.map((hamlet, index) => (
				<HamletCard
					key={hamlet.id}
					term={term}
					hasRw={hasRw}
					hamlet={hamlet}
					index={index}
					count={hamlets.length}
					onMove={(to) => void moveHamlet(index, to)}
					onDialogue={setDialogue}
					onChanged={refresh}
				/>
			))}

			<UnitDialogs
				term={term}
				dialogue={dialogue}
				onClose={() => setDialogue(null)}
				onChanged={refresh}
			/>
		</div>
	);
}

function HamletCard({
	term,
	hasRw,
	hamlet,
	index,
	count,
	onMove,
	onDialogue,
	onChanged,
}: Readonly<{
	term: string;
	hasRw: boolean;
	hamlet: HamletNode;
	index: number;
	count: number;
	onMove: (to: number) => void;
	onDialogue: (dialogue: Dialogue) => void;
	onChanged: () => Promise<unknown>;
}>) {
	const unit = hamletUnit(term, hamlet);
	const title = headTitle(term);
	const childLevel = hasRw ? "RW" : "RT";
	return (
		<section aria-label={unit.label}>
			<Card>
				<CardHeader className="flex flex-row flex-wrap items-center justify-between gap-2">
					<div className="grid gap-1">
						<CardTitle className="flex items-center gap-2">
							{unit.label}
							{hamlet.is_active ? null : (
								<Badge variant="secondary">nonaktif</Badge>
							)}
						</CardTitle>
						<div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
							{hamlet.head ? (
								<span>
									{title}: {hamlet.head.name}
								</span>
							) : (
								<>
									<span>{title} belum tercatat</span>
									<Badge variant="outline">Perlu dilengkapi</Badge>
								</>
							)}
						</div>
					</div>
					<div className="flex items-center gap-1">
						<OrderButtons
							index={index}
							count={count}
							label={unit.label}
							onMove={onMove}
						/>
						<Button
							type="button"
							variant="outline"
							size="sm"
							onClick={() =>
								onDialogue({
									type: "add-child",
									parentId: hamlet.id,
									level: childLevel,
								})
							}
						>
							<PlusIcon aria-hidden="true" />
							Tambah {childLevel}
						</Button>
						<UnitMenu
							unit={unit}
							onDialogue={onDialogue}
							onChanged={onChanged}
						/>
					</div>
				</CardHeader>
				<CardContent className="grid gap-3">
					{hasRw
						? hamlet.rws.map((rw) => (
								<RwRow
									key={rw.id}
									rw={rw}
									onDialogue={onDialogue}
									onChanged={onChanged}
								/>
							))
						: null}
					{hasRw ? null : (
						<RtBadges
							rts={hamlet.rts}
							onDialogue={onDialogue}
							onChanged={onChanged}
						/>
					)}
				</CardContent>
			</Card>
		</section>
	);
}

function RwRow({
	rw,
	onDialogue,
	onChanged,
}: Readonly<{
	rw: RwNode;
	onDialogue: (dialogue: Dialogue) => void;
	onChanged: () => Promise<unknown>;
}>) {
	const unit = rwUnit(rw);
	return (
		<div className="flex flex-wrap items-center gap-2 rounded-lg border p-2">
			<span className="font-medium">{unit.label}</span>
			{rw.is_active ? null : <Badge variant="secondary">nonaktif</Badge>}
			<div className="flex flex-wrap items-center gap-1">
				<RtBadges rts={rw.rts} onDialogue={onDialogue} onChanged={onChanged} />
			</div>
			<div className="ml-auto flex items-center gap-1">
				<Button
					type="button"
					variant="outline"
					size="sm"
					onClick={() =>
						onDialogue({ type: "add-child", parentId: rw.id, level: "RT" })
					}
				>
					<PlusIcon aria-hidden="true" />
					Tambah RT
				</Button>
				<UnitMenu unit={unit} onDialogue={onDialogue} onChanged={onChanged} />
			</div>
		</div>
	);
}

function RtBadges({
	rts,
	onDialogue,
	onChanged,
}: Readonly<{
	rts: { id: string; number: number; is_active: boolean }[];
	onDialogue: (dialogue: Dialogue) => void;
	onChanged: () => Promise<unknown>;
}>) {
	return (
		<>
			{rts.map((rt) => {
				const unit = rtUnit(rt);
				return (
					<UnitMenu
						key={rt.id}
						unit={unit}
						onDialogue={onDialogue}
						onChanged={onChanged}
						badge
					/>
				);
			})}
		</>
	);
}

function UnitMenu({
	unit,
	badge = false,
	onDialogue,
	onChanged,
}: Readonly<{
	unit: Unit;
	badge?: boolean;
	onDialogue: (dialogue: Dialogue) => void;
	onChanged: () => Promise<unknown>;
}>) {
	const deactivate = useDeactivateRegionUnit();
	const reactivate = useReactivateRegionUnit();
	const remove = useDeleteRegionUnit();

	async function run(action: () => Promise<unknown>, done: string) {
		try {
			await action();
			toast.success(done);
		} catch (error) {
			toast.error(messageFor(errorCode(error)));
		}
		await onChanged();
	}

	return (
		<DropdownMenu>
			{badge ? (
				<DropdownMenuTrigger
					className={badgeVariants({
						variant: unit.isActive ? "outline" : "secondary",
					})}
				>
					{unit.label}
					{unit.isActive ? "" : " nonaktif"}
				</DropdownMenuTrigger>
			) : (
				<DropdownMenuTrigger
					render={
						<Button
							type="button"
							variant="ghost"
							size="icon"
							aria-label={`Menu ${unit.label}`}
						/>
					}
				>
					<MoreHorizontalIcon aria-hidden="true" />
				</DropdownMenuTrigger>
			)}
			<DropdownMenuContent align="end">
				<DropdownMenuItem
					onClick={() =>
						onDialogue(
							unit.kind === "Hamlet"
								? { type: "rename", unit }
								: { type: "renumber", unit },
						)
					}
				>
					{unit.kind === "Hamlet" ? "Ubah nama" : "Ubah nomor"}
				</DropdownMenuItem>
				{unit.isActive ? (
					<DropdownMenuItem
						onClick={() =>
							void run(
								() => deactivate.mutateAsync({ id: unit.id }),
								`${unit.label} dinonaktifkan.`,
							)
						}
					>
						Nonaktifkan
					</DropdownMenuItem>
				) : (
					<DropdownMenuItem
						onClick={() =>
							void run(
								() => reactivate.mutateAsync({ id: unit.id }),
								`${unit.label} diaktifkan kembali.`,
							)
						}
					>
						Aktifkan kembali
					</DropdownMenuItem>
				)}
				{unit.hasChildren ? null : (
					<DropdownMenuItem
						variant="destructive"
						onClick={() =>
							void run(
								() => remove.mutateAsync({ id: unit.id }),
								`${unit.label} dihapus.`,
							)
						}
					>
						Hapus
					</DropdownMenuItem>
				)}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}

function UnitDialogs({
	term,
	dialogue,
	onClose,
	onChanged,
}: Readonly<{
	term: string;
	dialogue: Dialogue | null;
	onClose: () => void;
	onChanged: () => Promise<unknown>;
}>) {
	const createHamlet = useCreateHamlet();
	const createChild = useCreateRegionChild();
	const update = useUpdateRegionUnit();

	if (!dialogue) return <DialogShell open={false} onClose={onClose} />;

	async function submit(value: string) {
		if (!dialogue) return;
		const number = Number(value.trim());
		switch (dialogue.type) {
			case "add-hamlet":
				await createHamlet.mutateAsync({ data: { name: value.trim() } });
				break;
			case "rename":
				await update.mutateAsync({
					id: dialogue.unit.id,
					data: { name: value.trim() },
				});
				break;
			case "add-child":
				await createChild.mutateAsync({
					id: dialogue.parentId,
					data: { number },
				});
				break;
			case "renumber":
				await update.mutateAsync({ id: dialogue.unit.id, data: { number } });
				break;
		}
		await onChanged();
	}

	const named = dialogue.type === "add-hamlet" || dialogue.type === "rename";
	const title =
		dialogue.type === "add-hamlet"
			? `Tambah ${term}`
			: dialogue.type === "rename"
				? "Ubah nama"
				: dialogue.type === "add-child"
					? `Tambah ${dialogue.level}`
					: "Ubah nomor";
	const subject =
		dialogue.type === "rename" || dialogue.type === "renumber"
			? dialogue.unit.label
			: null;
	const initial =
		dialogue.type === "rename"
			? (dialogue.unit.name ?? "")
			: dialogue.type === "renumber"
				? String(dialogue.unit.number ?? "")
				: "";

	return (
		<DialogShell open onClose={onClose}>
			<UnitForm
				// A fresh form for every dialog, so nothing carries over.
				key={`${dialogue.type}-${"unit" in dialogue ? dialogue.unit.id : ""}`}
				title={title}
				subject={subject}
				label={named ? `Nama ${term}` : "Nomor"}
				hint={
					named
						? `Tanpa kata "${term}", mis. "I Cikadu".`
						: "Angka 1 sampai 999."
				}
				numeric={!named}
				initial={initial}
				onSubmit={submit}
				onClose={onClose}
			/>
		</DialogShell>
	);
}

function DialogShell({
	open,
	onClose,
	children,
}: Readonly<{
	open: boolean;
	onClose: () => void;
	children?: React.ReactNode;
}>) {
	return (
		<Dialog
			open={open}
			onOpenChange={(next) => {
				if (!next) onClose();
			}}
		>
			<DialogContent>{children}</DialogContent>
		</Dialog>
	);
}

// RW and RT numbers: 1 to 999, digits only, as the API accepts them.
function validNumber(value: string): boolean {
	const text = value.trim();
	return /^\d{1,3}$/.test(text) && Number(text) >= 1;
}

function UnitForm({
	title,
	subject,
	label,
	hint,
	numeric,
	initial,
	onSubmit,
	onClose,
}: Readonly<{
	title: string;
	subject: string | null;
	label: string;
	hint: string;
	numeric: boolean;
	initial: string;
	onSubmit: (value: string) => Promise<void>;
	onClose: () => void;
}>) {
	const [value, setValue] = useState(initial);
	const [pending, setPending] = useState(false);
	const [invalid, setInvalid] = useState(false);
	const empty = value.trim() === "";

	async function save() {
		if (empty || pending) return;
		if (numeric && !validNumber(value)) {
			setInvalid(true);
			return;
		}
		setInvalid(false);
		setPending(true);
		try {
			await onSubmit(value);
			onClose();
		} catch (error) {
			toast.error(messageFor(errorCode(error)));
			setPending(false);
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
				<DialogTitle>{title}</DialogTitle>
				<DialogDescription>
					{subject ?? "Perubahan langsung tampil di situs."}
				</DialogDescription>
			</DialogHeader>
			<Field>
				<FieldLabel htmlFor="region-value">{label}</FieldLabel>
				<Input
					id="region-value"
					autoComplete="off"
					inputMode={numeric ? "numeric" : undefined}
					value={value}
					aria-invalid={invalid ? true : undefined}
					aria-describedby={invalid ? "region-value-error" : undefined}
					onChange={(e) => setValue(e.target.value)}
				/>
				<FieldDescription>{hint}</FieldDescription>
				{invalid ? (
					<p
						id="region-value-error"
						role="alert"
						className="text-sm text-destructive"
					>
						{messageFor("number_invalid")}
					</p>
				) : null}
			</Field>
			<DialogFooter>
				<Button type="button" variant="outline" onClick={onClose}>
					Batal
				</Button>
				<Button type="submit" disabled={empty || pending}>
					{pending ? "Menyimpan…" : "Simpan"}
				</Button>
			</DialogFooter>
		</form>
	);
}
