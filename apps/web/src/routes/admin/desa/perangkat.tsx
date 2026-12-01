import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { MoreHorizontalIcon, PlusIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/admin/government/error-message";
import {
	OfficialDialog,
	type OfficialTarget,
} from "@/admin/government/official-dialog";
import {
	PositionDialog,
	type PositionTarget,
} from "@/admin/government/position-dialog";
import {
	TenureDialog,
	type TenureTarget,
} from "@/admin/government/tenure-dialog";
import { OrderButtons } from "@/admin/order-buttons";
import { RequirePermission } from "@/admin/require-permission";
import { initials } from "@/admin/session";
import {
	getListOfficialsQueryKey,
	getListPositionsQueryKey,
	getListTenuresQueryKey,
	useDeactivateOfficial,
	useDeactivatePosition,
	useListOfficials,
	useListPositions,
	useListTenures,
	useReactivateOfficial,
	useReactivatePosition,
	useReorderPositions,
} from "@/api/generated/government/government";
import type {
	MediaRef,
	OfficialRef,
	OfficialSummary,
	PositionDetail,
	TenureDetail,
} from "@/api/generated/model";
import {
	getGetPublicVillageQueryKey,
	getPublicVillage,
} from "@/api/generated/public/public";
import {
	getGetRegionTreeQueryKey,
	useGetRegionTree,
} from "@/api/generated/region/region";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { move } from "@/lib/reorder";
import { formatDate, TENURE_KIND_LABELS, todayIn } from "@/lib/tenure-labels";

export const Route = createFileRoute("/admin/desa/perangkat")({
	head: () => ({ meta: [{ title: "Perangkat desa · Admin Pranata" }] }),
	component: () => (
		<RequirePermission permission="village.manage">
			<GovernmentPage />
		</RequirePermission>
	),
});

const FALLBACK_TIME_ZONE = "Asia/Jakarta";

function photoUrl(photo: MediaRef | null | undefined): string | null {
	const variants = [...(photo?.variants ?? [])].sort(
		(a, b) => a.width - b.width,
	);
	return (variants.find((v) => v.width >= 96) ?? variants.at(-1))?.url ?? null;
}

function GovernmentPage() {
	const queryClient = useQueryClient();
	const active = useListTenures({ status: "active" });
	const ended = useListTenures({ status: "ended" });
	const positions = useListPositions();
	const officials = useListOfficials();
	const tree = useGetRegionTree();
	// Not the generated hook: the public home shares that module, and a hook
	// used here would pull react-query into the public bundle.
	const village = useQuery({
		queryKey: getGetPublicVillageQueryKey(),
		queryFn: ({ signal }) => getPublicVillage({ signal }),
	});
	const reorder = useReorderPositions();
	const [tenure, setTenure] = useState<TenureTarget | null>(null);
	const [position, setPosition] = useState<PositionTarget | null>(null);
	const [official, setOfficial] = useState<OfficialTarget | null>(null);

	const failed = [active, ended, positions, officials, tree].find(
		(q) => q.isError,
	);
	if (failed) {
		return (
			<p role="alert" className="text-destructive">
				{errorMessage(failed.error)}
			</p>
		);
	}
	if (
		!active.data ||
		!ended.data ||
		!positions.data ||
		!officials.data ||
		!tree.data
	) {
		return (
			<div className="mx-auto flex max-w-5xl flex-col gap-4">
				<Skeleton className="h-8 w-48" />
				<Skeleton className="h-64 w-full" />
			</div>
		);
	}

	const term = tree.data.hamlet_term;
	const today = todayIn(village.data?.time_zone ?? FALLBACK_TIME_ZONE);
	const allPositions = positions.data;
	// Hamlets that still need a head Position, active ones only.
	const withHead = new Set(
		allPositions.flatMap((p) => (p.hamlet ? [p.hamlet.id] : [])),
	);
	const freeHamlets = tree.data.hamlets
		.filter((h) => h.is_active && !withHead.has(h.id))
		.map((h) => ({ id: h.id, name: h.name }));

	// A Tenure changes what Positions, Officials and the Wilayah screen show.
	const refresh = async () => {
		await Promise.all(
			[
				getListTenuresQueryKey(),
				getListPositionsQueryKey(),
				getListOfficialsQueryKey(),
				getGetRegionTreeQueryKey(),
			].map((queryKey) => queryClient.invalidateQueries({ queryKey })),
		);
	};

	async function movePosition(from: number, to: number) {
		const ids = move(
			allPositions.map((p) => p.id),
			from,
			to,
		);
		try {
			await reorder.mutateAsync({ data: { ids } });
		} catch (error) {
			toast.error(errorMessage(error));
		}
		await refresh();
	}

	return (
		<div className="mx-auto flex max-w-5xl flex-col gap-4">
			<div className="flex flex-wrap items-start justify-between gap-3">
				<div className="grid gap-1">
					<h2 className="text-xl font-semibold">Perangkat desa</h2>
					<p className="text-sm text-muted-foreground">
						Masa jabatan disimpan sebagai riwayat dan tidak pernah dihapus.
					</p>
				</div>
				<div className="flex flex-wrap gap-2">
					<Button
						type="button"
						variant="outline"
						onClick={() => setPosition({ kind: "create" })}
					>
						Tambah jabatan
					</Button>
					<Button type="button" onClick={() => setTenure({ kind: "create" })}>
						<PlusIcon aria-hidden="true" />
						Catat masa jabatan
					</Button>
				</div>
			</div>

			<Tabs defaultValue="menjabat">
				<TabsList>
					<TabsTrigger value="menjabat">
						Menjabat ({active.data.length})
					</TabsTrigger>
					<TabsTrigger value="riwayat">
						Riwayat ({ended.data.length})
					</TabsTrigger>
					<TabsTrigger value="jabatan">Jabatan</TabsTrigger>
					<TabsTrigger value="perangkat">Daftar perangkat</TabsTrigger>
				</TabsList>
				<TabsContent value="menjabat">
					<TenureTable
						rows={active.data}
						history={false}
						onEdit={(t) => setTenure({ kind: "edit", tenure: t })}
						onEnd={(t) => setTenure({ kind: "end", tenure: t })}
					/>
				</TabsContent>
				<TabsContent value="riwayat">
					<TenureTable
						rows={ended.data}
						history
						onEdit={(t) => setTenure({ kind: "edit", tenure: t })}
						onEnd={() => undefined}
					/>
				</TabsContent>
				<TabsContent value="jabatan">
					<PositionTable
						rows={allPositions}
						onMove={(from, to) => void movePosition(from, to)}
						onRename={(p) => setPosition({ kind: "rename", position: p })}
						onChanged={refresh}
					/>
				</TabsContent>
				<TabsContent value="perangkat">
					<OfficialTable
						rows={officials.data}
						onEdit={(o) => setOfficial({ kind: "edit", official: o })}
						onChanged={refresh}
					/>
				</TabsContent>
			</Tabs>

			<TenureDialog
				target={tenure}
				positions={allPositions.filter((p) => p.is_active)}
				officials={officials.data.filter((o) => o.is_active)}
				today={today}
				onClose={() => setTenure(null)}
				onSaved={refresh}
			/>
			<PositionDialog
				target={position}
				term={term}
				freeHamlets={freeHamlets}
				onClose={() => setPosition(null)}
				onSaved={refresh}
			/>
			<OfficialDialog
				target={official}
				onClose={() => setOfficial(null)}
				onSaved={refresh}
			/>
		</div>
	);
}

function Avatar({
	name,
	photo,
}: Readonly<{ name: string; photo?: MediaRef | null }>) {
	const url = photoUrl(photo);
	return url ? (
		<img
			src={url}
			alt=""
			className="size-8 shrink-0 rounded-lg object-cover"
			width={32}
			height={32}
		/>
	) : (
		<span
			aria-hidden="true"
			className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted text-xs font-medium"
		>
			{initials(name)}
		</span>
	);
}

function OfficialCell({ official }: Readonly<{ official: OfficialRef }>) {
	return (
		<div className="flex items-center gap-3">
			<Avatar name={official.name} photo={official.photo} />
			<span className="grid leading-tight">
				<span className="font-medium">{official.name}</span>
				<span className="text-xs text-muted-foreground">
					{official.nipd ? `NIPD ${official.nipd}` : "Tanpa NIPD"}
				</span>
			</span>
		</div>
	);
}

function RowMenu({
	label,
	children,
}: Readonly<{ label: string; children: React.ReactNode }>) {
	return (
		<DropdownMenu>
			<DropdownMenuTrigger
				render={
					<Button
						type="button"
						variant="ghost"
						size="icon"
						aria-label={label}
					/>
				}
			>
				<MoreHorizontalIcon aria-hidden="true" />
			</DropdownMenuTrigger>
			<DropdownMenuContent align="end">{children}</DropdownMenuContent>
		</DropdownMenu>
	);
}

function Empty({ children }: Readonly<{ children: React.ReactNode }>) {
	return (
		<p className="rounded-lg border border-dashed p-6 text-center text-sm text-muted-foreground">
			{children}
		</p>
	);
}

function TenureTable({
	rows,
	history,
	onEdit,
	onEnd,
}: Readonly<{
	rows: TenureDetail[];
	history: boolean;
	onEdit: (tenure: TenureDetail) => void;
	onEnd: (tenure: TenureDetail) => void;
}>) {
	if (rows.length === 0) {
		return (
			<Empty>
				{history
					? "Belum ada masa jabatan yang berakhir."
					: "Belum ada perangkat desa yang menjabat."}
			</Empty>
		);
	}
	return (
		<Table>
			<TableHeader>
				<TableRow>
					<TableHead>Perangkat desa</TableHead>
					<TableHead>Jabatan</TableHead>
					<TableHead>Jenis</TableHead>
					<TableHead>Mulai</TableHead>
					{history ? <TableHead>Selesai</TableHead> : null}
					<TableHead>Nomor SK</TableHead>
					<TableHead>
						<span className="sr-only">Aksi</span>
					</TableHead>
				</TableRow>
			</TableHeader>
			<TableBody>
				{rows.map((row) => (
					<TableRow key={row.id}>
						<TableCell>
							<OfficialCell official={row.official} />
						</TableCell>
						<TableCell>{row.position.title}</TableCell>
						<TableCell>
							<Badge variant="secondary">{TENURE_KIND_LABELS[row.kind]}</Badge>
						</TableCell>
						<TableCell>{formatDate(row.starts_on)}</TableCell>
						{history ? (
							<TableCell>
								{row.ends_on ? formatDate(row.ends_on) : "—"}
							</TableCell>
						) : null}
						<TableCell>{row.decree_number || "—"}</TableCell>
						<TableCell className="text-right">
							<RowMenu
								label={`Menu ${row.official.name}, ${row.position.title}`}
							>
								<DropdownMenuItem onClick={() => onEdit(row)}>
									Ubah
								</DropdownMenuItem>
								{history ? null : (
									<DropdownMenuItem onClick={() => onEnd(row)}>
										Akhiri masa jabatan
									</DropdownMenuItem>
								)}
							</RowMenu>
						</TableCell>
					</TableRow>
				))}
			</TableBody>
		</Table>
	);
}

function PositionTable({
	rows,
	onMove,
	onRename,
	onChanged,
}: Readonly<{
	rows: PositionDetail[];
	onMove: (from: number, to: number) => void;
	onRename: (position: PositionDetail) => void;
	onChanged: () => Promise<unknown>;
}>) {
	const deactivate = useDeactivatePosition();
	const reactivate = useReactivatePosition();

	async function run(action: () => Promise<unknown>, done: string) {
		try {
			await action();
			toast.success(done);
		} catch (error) {
			toast.error(errorMessage(error));
		}
		await onChanged();
	}

	return (
		<Table>
			<TableHeader>
				<TableRow>
					<TableHead>Jabatan</TableHead>
					<TableHead>Pemegang</TableHead>
					<TableHead>Urutan</TableHead>
					<TableHead>
						<span className="sr-only">Aksi</span>
					</TableHead>
				</TableRow>
			</TableHeader>
			<TableBody>
				{rows.map((row, index) => (
					<TableRow key={row.id}>
						<TableCell>
							<span className="font-medium">{row.title}</span>
							{row.is_active ? null : (
								<Badge variant="secondary" className="ml-2">
									nonaktif
								</Badge>
							)}
						</TableCell>
						<TableCell>
							{row.current ? (
								row.current.official.name
							) : (
								<span className="text-muted-foreground">Belum terisi</span>
							)}
						</TableCell>
						<TableCell>
							<OrderButtons
								index={index}
								count={rows.length}
								label={row.title}
								onMove={(to) => onMove(index, to)}
							/>
						</TableCell>
						<TableCell className="text-right">
							<RowMenu label={`Menu ${row.title}`}>
								{row.kind === "hamlet_head" ? null : (
									<DropdownMenuItem onClick={() => onRename(row)}>
										Ubah nama
									</DropdownMenuItem>
								)}
								{row.is_active ? (
									<DropdownMenuItem
										onClick={() =>
											void run(
												() => deactivate.mutateAsync({ id: row.id }),
												`${row.title} dinonaktifkan.`,
											)
										}
									>
										Nonaktifkan
									</DropdownMenuItem>
								) : (
									<DropdownMenuItem
										onClick={() =>
											void run(
												() => reactivate.mutateAsync({ id: row.id }),
												`${row.title} diaktifkan kembali.`,
											)
										}
									>
										Aktifkan kembali
									</DropdownMenuItem>
								)}
							</RowMenu>
						</TableCell>
					</TableRow>
				))}
			</TableBody>
		</Table>
	);
}

function OfficialTable({
	rows,
	onEdit,
	onChanged,
}: Readonly<{
	rows: OfficialSummary[];
	onEdit: (official: OfficialSummary) => void;
	onChanged: () => Promise<unknown>;
}>) {
	const deactivate = useDeactivateOfficial();
	const reactivate = useReactivateOfficial();

	async function run(action: () => Promise<unknown>, done: string) {
		try {
			await action();
			toast.success(done);
		} catch (error) {
			toast.error(errorMessage(error));
		}
		await onChanged();
	}

	if (rows.length === 0) return <Empty>Belum ada perangkat desa.</Empty>;
	return (
		<Table>
			<TableHeader>
				<TableRow>
					<TableHead>Perangkat desa</TableHead>
					<TableHead>Menjabat sebagai</TableHead>
					<TableHead>Status</TableHead>
					<TableHead>
						<span className="sr-only">Aksi</span>
					</TableHead>
				</TableRow>
			</TableHeader>
			<TableBody>
				{rows.map((row) => (
					<TableRow key={row.id}>
						<TableCell>
							<OfficialCell official={row} />
						</TableCell>
						<TableCell>
							{row.positions.length > 0 ? (
								row.positions.join(", ")
							) : (
								<span className="text-muted-foreground">—</span>
							)}
						</TableCell>
						<TableCell>
							<Badge variant={row.is_active ? "outline" : "secondary"}>
								{row.is_active ? "Aktif" : "Nonaktif"}
							</Badge>
						</TableCell>
						<TableCell className="text-right">
							<RowMenu label={`Menu ${row.name}`}>
								<DropdownMenuItem onClick={() => onEdit(row)}>
									Ubah
								</DropdownMenuItem>
								{row.is_active ? (
									<DropdownMenuItem
										onClick={() =>
											void run(
												() => deactivate.mutateAsync({ id: row.id }),
												`${row.name} dinonaktifkan.`,
											)
										}
									>
										Nonaktifkan
									</DropdownMenuItem>
								) : (
									<DropdownMenuItem
										onClick={() =>
											void run(
												() => reactivate.mutateAsync({ id: row.id }),
												`${row.name} diaktifkan kembali.`,
											)
										}
									>
										Aktifkan kembali
									</DropdownMenuItem>
								)}
							</RowMenu>
						</TableCell>
					</TableRow>
				))}
			</TableBody>
		</Table>
	);
}
