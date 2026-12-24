import { PlusIcon } from "lucide-react";
import { DataTable } from "@/admin/data-table";
import {
	ActiveToggleItem,
	Empty,
	RowMenu,
	useRunAction,
} from "@/admin/government/shared";
import { OrderButtons } from "@/admin/order-buttons";
import { FormSection } from "@/admin/page";
import type { Landmark } from "@/api/generated/model";
import {
	useDeactivateLandmark,
	useReactivateLandmark,
} from "@/api/generated/village-map/village-map";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { CATEGORY_LABELS } from "@/lib/landmark-labels";

export function LandmarksCard({
	landmarks,
	onAdd,
	onEdit,
	onMove,
	onChanged,
}: Readonly<{
	landmarks: Landmark[];
	onAdd: () => void;
	onEdit: (landmark: Landmark) => void;
	onMove: (from: number, to: number) => void;
	onChanged: () => Promise<unknown>;
}>) {
	const deactivate = useDeactivateLandmark();
	const reactivate = useReactivateLandmark();
	const run = useRunAction(onChanged);

	return (
		<FormSection
			title="Titik penting"
			description="Sekolah, puskesmas, tempat ibadah, dan tempat lain yang tampil di peta. Titik yang sudah dibuat tidak dihapus, hanya dinonaktifkan."
			actions={
				<Button type="button" variant="outline" onClick={onAdd}>
					<PlusIcon data-icon="inline-start" />
					Tambah titik penting
				</Button>
			}
		>
			{landmarks.length === 0 ? (
				<Empty>Belum ada titik penting.</Empty>
			) : (
				<DataTable
					rows={landmarks}
					rowKey={(landmark) => landmark.id}
					columns={[
						{
							header: "Nama",
							cell: (landmark) => (
								<span className="font-medium">{landmark.name}</span>
							),
						},
						{
							header: "Kategori",
							cell: (landmark) => CATEGORY_LABELS[landmark.category],
						},
						{
							header: "Status",
							cell: (landmark) => (
								<Badge variant={landmark.is_active ? "outline" : "secondary"}>
									{landmark.is_active ? "Aktif" : "Nonaktif"}
								</Badge>
							),
						},
						{
							header: "Urutan",
							control: true,
							cell: (landmark, index) => (
								<OrderButtons
									index={index}
									count={landmarks.length}
									label={landmark.name}
									onMove={(to) => onMove(index, to)}
								/>
							),
						},
					]}
					menu={(landmark) => (
						<RowMenu label={`Menu ${landmark.name}`}>
							<DropdownMenuItem onClick={() => onEdit(landmark)}>
								Ubah
							</DropdownMenuItem>
							<ActiveToggleItem
								isActive={landmark.is_active}
								onDeactivate={() =>
									void run(
										() => deactivate.mutateAsync({ id: landmark.id }),
										`${landmark.name} dinonaktifkan.`,
									)
								}
								onReactivate={() =>
									void run(
										() => reactivate.mutateAsync({ id: landmark.id }),
										`${landmark.name} diaktifkan kembali.`,
									)
								}
							/>
						</RowMenu>
					)}
				/>
			)}
		</FormSection>
	);
}
