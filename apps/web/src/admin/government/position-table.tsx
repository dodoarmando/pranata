import { OrderButtons } from "@/admin/order-buttons";
import {
	useDeactivatePosition,
	useReactivatePosition,
} from "@/api/generated/government/government";
import type { PositionDetail } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { ActiveToggleItem, RowMenu, useRunAction } from "./shared";

export function PositionTable({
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

	const run = useRunAction(onChanged);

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
								{/* The village head is built in and always active. */}
								{row.kind === "village_head" ? null : (
									<ActiveToggleItem
										isActive={row.is_active}
										onDeactivate={() =>
											void run(
												() => deactivate.mutateAsync({ id: row.id }),
												`${row.title} dinonaktifkan.`,
											)
										}
										onReactivate={() =>
											void run(
												() => reactivate.mutateAsync({ id: row.id }),
												`${row.title} diaktifkan kembali.`,
											)
										}
									/>
								)}
							</RowMenu>
						</TableCell>
					</TableRow>
				))}
			</TableBody>
		</Table>
	);
}
