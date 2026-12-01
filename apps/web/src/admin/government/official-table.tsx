import {
	useDeactivateOfficial,
	useReactivateOfficial,
} from "@/api/generated/government/government";
import type { OfficialSummary } from "@/api/generated/model";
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
						</TableCell>
					</TableRow>
				))}
			</TableBody>
		</Table>
	);
}
