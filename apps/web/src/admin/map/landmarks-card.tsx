import { PlusIcon } from "lucide-react";
import {
	ActiveToggleItem,
	Empty,
	RowMenu,
	useRunAction,
} from "@/admin/government/shared";
import { OrderButtons } from "@/admin/order-buttons";
import type { Landmark } from "@/api/generated/model";
import {
	useDeactivateLandmark,
	useReactivateLandmark,
} from "@/api/generated/village-map/village-map";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardAction,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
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
		<Card>
			<CardHeader>
				<CardTitle>Titik penting</CardTitle>
				<CardDescription>
					Sekolah, puskesmas, tempat ibadah, dan tempat lain yang tampil di
					peta. Titik yang sudah dibuat tidak dihapus, hanya dinonaktifkan.
				</CardDescription>
				<CardAction>
					<Button type="button" onClick={onAdd}>
						<PlusIcon data-icon="inline-start" />
						Tambah titik penting
					</Button>
				</CardAction>
			</CardHeader>
			<CardContent>
				{landmarks.length === 0 ? (
					<Empty>Belum ada titik penting.</Empty>
				) : (
					<Table>
						<TableHeader>
							<TableRow>
								<TableHead>Nama</TableHead>
								<TableHead>Kategori</TableHead>
								<TableHead>Status</TableHead>
								<TableHead>
									<span className="sr-only">Aksi</span>
								</TableHead>
							</TableRow>
						</TableHeader>
						<TableBody>
							{landmarks.map((landmark, index) => (
								<TableRow key={landmark.id}>
									<TableCell className="font-medium">{landmark.name}</TableCell>
									<TableCell>{CATEGORY_LABELS[landmark.category]}</TableCell>
									<TableCell>
										<Badge
											variant={landmark.is_active ? "default" : "secondary"}
										>
											{landmark.is_active ? "Aktif" : "Nonaktif"}
										</Badge>
									</TableCell>
									<TableCell className="text-right whitespace-nowrap">
										<OrderButtons
											index={index}
											count={landmarks.length}
											label={landmark.name}
											onMove={(to) => onMove(index, to)}
										/>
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
									</TableCell>
								</TableRow>
							))}
						</TableBody>
					</Table>
				)}
			</CardContent>
		</Card>
	);
}
