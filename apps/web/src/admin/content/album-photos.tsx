import { useQueryClient } from "@tanstack/react-query";
import { TrashIcon } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { ConfirmDeleteDialog } from "@/admin/apbdes/shared";
import { PhotoBatchUpload } from "@/admin/content/photo-batch-upload";
import { OrderButtons } from "@/admin/order-buttons";
import { errorCode } from "@/api/fetcher";
import {
	getAlbum,
	getGetAlbumQueryKey,
	useAddAlbumPhotos,
	useRemoveAlbumPhoto,
	useReorderAlbumPhotos,
	useUpdateAlbumPhoto,
} from "@/api/generated/albums/albums";
import { getListContentQueryKey } from "@/api/generated/content/content";
import type { Album, AlbumPhoto } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import type { AlbumOrder } from "@/lib/attach-queue";
import { messageFor } from "@/lib/errors";
import { pickVariant } from "@/lib/media";
import { move } from "@/lib/reorder";

const CAPTION_MAX = 200;
const THUMBNAIL_WIDTH = 480;

// The photos of an Album. Each change goes to the server at once and does not
// touch the form's version (the Album's `updated_at` stays), so the form never
// turns stale because of them. `album` is what the server holds.
export function AlbumPhotos({
	album,
	readOnly,
}: Readonly<{ album: Album; readOnly: boolean }>) {
	const queryClient = useQueryClient();
	const add = useAddAlbumPhotos();
	const remove = useRemoveAlbumPhoto();
	const reorder = useReorderAlbumPhotos();
	const photos = album.photos;

	// The list of Albums shows the cover and the count.
	async function refresh() {
		await Promise.all([
			queryClient.invalidateQueries({
				queryKey: getGetAlbumQueryKey(album.id),
			}),
			queryClient.invalidateQueries({ queryKey: getListContentQueryKey() }),
		]);
	}

	async function run(change: () => Promise<unknown>) {
		try {
			await change();
		} catch (error) {
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		} finally {
			await refresh();
		}
	}

	// One photo at a time; a refusal goes back to the photo's own row, which
	// offers "Coba lagi".
	async function attach(assetId: string) {
		try {
			await add.mutateAsync({ id: album.id, data: { asset_ids: [assetId] } });
		} finally {
			await refresh();
		}
	}

	// Photos are attached as they get ready, so a small photo picked later can
	// land before a large one, and a retried one lands at the end. `order` puts
	// them back by pick. A failure leaves the photos attached.
	async function keepPickOrder(order: AlbumOrder) {
		try {
			const current = await getAlbum(album.id);
			const ids = order(current.photos.map((photo) => photo.asset.id));
			if (ids) await reorder.mutateAsync({ id: album.id, data: { ids } });
		} catch (error) {
			toast.error(messageFor(errorCode(error) ?? "internal_error"));
		} finally {
			await refresh();
		}
	}

	const [doomed, setDoomed] = useState<{ id: string; number: number } | null>(
		null,
	);

	async function destroy(assetId: string) {
		await run(async () => {
			await remove.mutateAsync({ id: album.id, assetId });
			toast.success("Foto dihapus dari album.");
		});
		setDoomed(null);
	}

	// A photo cannot move or go while another change is on its way.
	const busy = add.isPending || remove.isPending || reorder.isPending;

	return (
		<Card>
			<CardHeader>
				<CardTitle>Foto</CardTitle>
				<CardDescription>
					{photos.length === 0
						? "Belum ada foto."
						: `${photos.length} foto. Perubahan foto langsung tersimpan.`}
				</CardDescription>
			</CardHeader>
			<CardContent className="flex flex-col gap-4">
				{readOnly ? null : (
					<PhotoBatchUpload onUploaded={attach} onReorder={keepPickOrder} />
				)}
				{photos.length > 0 ? (
					<ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
						{photos.map((photo, index) => (
							<PhotoCard
								key={photo.asset.id}
								albumId={album.id}
								photo={photo}
								index={index}
								count={photos.length}
								readOnly={readOnly}
								busy={busy}
								onRemove={() =>
									setDoomed({ id: photo.asset.id, number: index + 1 })
								}
								onMove={(to) =>
									void run(() =>
										reorder.mutateAsync({
											id: album.id,
											data: {
												ids: move(
													photos.map((other) => other.asset.id),
													index,
													to,
												),
											},
										}),
									)
								}
								onFailed={() => void refresh()}
							/>
						))}
					</ul>
				) : null}
				<ConfirmDeleteDialog
					open={doomed !== null}
					title={`Hapus foto ${doomed?.number ?? ""}?`}
					description="Foto ini langsung hilang dari album, juga di situs bila albumnya sudah terbit."
					busy={remove.isPending}
					onConfirm={() => doomed && void destroy(doomed.id)}
					onClose={() => setDoomed(null)}
				/>
			</CardContent>
		</Card>
	);
}

function PhotoCard({
	albumId,
	photo,
	index,
	count,
	readOnly,
	busy,
	onRemove,
	onMove,
	onFailed,
}: Readonly<{
	albumId: string;
	photo: AlbumPhoto;
	index: number;
	count: number;
	readOnly: boolean;
	busy: boolean;
	onRemove: () => void;
	onMove: (to: number) => void;
	onFailed: () => void;
}>) {
	const update = useUpdateAlbumPhoto();
	const [caption, setCaption] = useState(photo.caption ?? "");
	// What the server holds, to save only a changed caption.
	const [saved, setSaved] = useState(photo.caption ?? "");
	const [error, setError] = useState<string | null>(null);
	const number = index + 1;
	const variant = pickVariant(photo.asset.variants, THUMBNAIL_WIDTH);

	async function save() {
		const next = caption.trim();
		if (next === saved) return;
		try {
			await update.mutateAsync({
				id: albumId,
				assetId: photo.asset.id,
				data: { caption: next || null },
			});
			setSaved(next);
			setError(null);
		} catch (failure) {
			setError(messageFor(errorCode(failure) ?? "internal_error"));
			onFailed();
		}
	}

	// A phone sets the photo beside its caption and buttons: two cards to a row
	// would leave a caption no room to be read.
	return (
		<li className="grid min-w-0 grid-cols-[6.5rem_minmax(0,1fr)] content-start items-start gap-3 rounded-lg border p-2 sm:grid-cols-1 sm:gap-2">
			{variant ? (
				<img
					src={variant.url}
					alt={`Foto ${number}`}
					loading="lazy"
					className="aspect-4/3 w-full rounded-md object-cover"
				/>
			) : (
				<div
					role="img"
					aria-label={`Foto ${number}`}
					className="grid aspect-4/3 w-full place-items-center bg-muted text-center text-sm text-muted-foreground"
				>
					{photo.asset.status === "failed" ? "Gagal diproses" : "Memproses…"}
				</div>
			)}
			<div className="grid min-w-0 gap-2">
				<Input
					aria-label={`Keterangan foto ${number}`}
					placeholder="Keterangan"
					maxLength={CAPTION_MAX}
					autoComplete="off"
					readOnly={readOnly}
					value={caption}
					aria-invalid={error ? true : undefined}
					onChange={(event) => setCaption(event.target.value)}
					onBlur={() => void save()}
				/>
				{error ? (
					<p role="alert" className="text-sm text-destructive">
						{error}
					</p>
				) : null}
				{readOnly ? null : (
					<div className="flex items-center justify-between gap-1">
						<div className="flex">
							<OrderButtons
								index={index}
								count={count}
								label={`foto ${number}`}
								sideways
								disabled={busy}
								onMove={onMove}
							/>
						</div>
						<Button
							type="button"
							variant="ghost"
							size="icon-sm"
							aria-label={`Hapus foto ${number}`}
							disabled={busy}
							onClick={onRemove}
						>
							<TrashIcon />
						</Button>
					</div>
				)}
			</div>
		</li>
	);
}
