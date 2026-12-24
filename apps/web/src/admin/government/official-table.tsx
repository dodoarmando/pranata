import { DataTable } from "@/admin/data-table";
import {
	useDeactivateOfficial,
	useReactivateOfficial,
} from "@/api/generated/government/government";
import type { OfficialSummary } from "@/api/generated/model";
import { Badge } from "@/components/ui/badge";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import {
	ActiveToggleItem,
	Empty,
	OfficialCell,
	RowMenu,
	useRunAction,
} from "./shared";

export function OfficialTable({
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

	const run = useRunAction(onChanged);

	if (rows.length === 0) return <Empty>Belum ada perangkat desa.</Empty>;
	return (
		<DataTable
			rows={rows}
			rowKey={(row) => row.id}
			columns={[
				{
					header: "Perangkat desa",
					cell: (row) => <OfficialCell official={row} />,
				},
				{
					header: "Menjabat sebagai",
					cell: (row) =>
						row.positions.length > 0 ? row.positions.join(", ") : null,
				},
				{
					header: "Status",
					cell: (row) => (
						<Badge variant={row.is_active ? "outline" : "secondary"}>
							{row.is_active ? "Aktif" : "Nonaktif"}
						</Badge>
					),
				},
			]}
			menu={(row) => (
				<RowMenu label={`Menu ${row.name}`}>
					<DropdownMenuItem onClick={() => onEdit(row)}>Ubah</DropdownMenuItem>
					<ActiveToggleItem
						isActive={row.is_active}
						onDeactivate={() =>
							void run(
								() => deactivate.mutateAsync({ id: row.id }),
								`${row.name} dinonaktifkan.`,
							)
						}
						onReactivate={() =>
							void run(
								() => reactivate.mutateAsync({ id: row.id }),
								`${row.name} diaktifkan kembali.`,
							)
						}
					/>
				</RowMenu>
			)}
		/>
	);
}
