import { useEffect, useState } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/admin/government/error-message";
import type { VillageMap } from "@/api/generated/model";
import {
	useDeleteVillageBoundary,
	usePutVillageBoundary,
} from "@/api/generated/village-map/village-map";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { FilePicker } from "@/components/ui/file-picker";
import { messageFor } from "@/lib/errors";

/** A parsed JSON object, or `null` for anything else (arrays, scalars, bad text). */
function parseObject(text: string): Record<string, unknown> | null {
	try {
		const value: unknown = JSON.parse(text);
		return typeof value === "object" && value !== null && !Array.isArray(value)
			? (value as Record<string, unknown>)
			: null;
	} catch {
		return null;
	}
}

export function BoundaryCard({
	hasBoundary,
	onBusy,
	onSaved,
	onDeleted,
}: Readonly<{
	hasBoundary: boolean;
	/** True while an upload or delete runs, so the map form is not saved meanwhile. */
	onBusy: (busy: boolean) => void;
	/** Gets the map the API answered with: it carries the new `updated_at`. */
	onSaved: (map: VillageMap) => void;
	onDeleted: () => Promise<unknown>;
}>) {
	const put = usePutVillageBoundary();
	const remove = useDeleteVillageBoundary();
	const [error, setError] = useState<string | null>(null);
	// Held until the refetch lands: a save before it would carry a stale `updated_at`.
	const [refreshing, setRefreshing] = useState(false);
	const busy = put.isPending || remove.isPending || refreshing;
	useEffect(() => onBusy(busy), [busy, onBusy]);

	async function upload(files: File[]) {
		const file = files[0];
		if (!file) return;
		setError(null);
		const body = parseObject(await file.text());
		if (!body) {
			setError(messageFor("boundary_invalid"));
			return;
		}
		try {
			onSaved(await put.mutateAsync({ data: body }));
			toast.success("Batas wilayah disimpan.");
		} catch (failure) {
			setError(errorMessage(failure));
		}
	}

	async function clear() {
		setError(null);
		try {
			await remove.mutateAsync();
			setRefreshing(true);
			await onDeleted();
			toast.success("Batas wilayah dihapus.");
		} catch (failure) {
			setError(errorMessage(failure));
		} finally {
			setRefreshing(false);
		}
	}

	return (
		<Card>
			<CardHeader>
				<CardTitle>Batas wilayah</CardTitle>
				<CardDescription>
					{hasBoundary
						? "Batas wilayah sudah diunggah dan tampil di peta."
						: "Belum ada batas wilayah."}
				</CardDescription>
			</CardHeader>
			<CardContent className="flex flex-col gap-3">
				<div className="flex flex-wrap gap-2">
					<FilePicker
						accept=".geojson,.json,application/geo+json,application/json"
						variant="outline"
						disabled={busy}
						onFiles={(files) => void upload(files)}
					>
						{hasBoundary ? "Ganti berkas batas" : "Unggah berkas batas"}
					</FilePicker>
					{hasBoundary ? (
						<Button
							type="button"
							variant="ghost"
							disabled={busy}
							onClick={() => void clear()}
						>
							Hapus batas
						</Button>
					) : null}
				</div>
				<p className="text-xs/relaxed text-muted-foreground">
					GeoJSON dengan koordinat bujur/lintang (WGS 84). Batas resmi biasanya
					tersedia dari pemerintah kabupaten.
				</p>
				{error ? (
					<p role="alert" className="text-xs/relaxed text-destructive">
						{error}
					</p>
				) : null}
			</CardContent>
		</Card>
	);
}
