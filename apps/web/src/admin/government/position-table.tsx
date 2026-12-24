import { DataTable } from "@/admin/data-table";
import { OrderButtons } from "@/admin/order-buttons";
import {
	useDeactivatePosition,
	useReactivatePosition,
} from "@/api/generated/government/government";
import type { PositionDetail } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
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
		<DataTable
			rows={rows}
			rowKey={(row) => row.id}
			columns={[
				{
					header: "Jabatan",
					cell: (row) => (
						<>
							<span className="font-medium">{row.title}</span>
							{row.is_active ? null : (
								<Badge variant="secondary" className="ml-2">
									nonaktif
								</Badge>
							)}
						</>
					),
				},
				{
					header: "Pemegang",
					cell: (row) =>
						row.current ? (
							row.current.official.name
						) : (
							<span className="text-muted-foreground">Belum terisi</span>
						),
				},
				{
					header: "Urutan",
					control: true,
					cell: (row, index) => (
						<OrderButtons
							index={index}
							count={rows.length}
							label={row.title}
							onMove={(to) => onMove(index, to)}
						/>
					),
				},
			]}
			menu={(row) => (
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
			)}
		/>
	);
}
