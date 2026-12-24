import { CheckCircle2Icon, ImagePlusIcon, RotateCcwIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { getMedia } from "@/api/generated/media/media";
import {
	errorText,
	FAILED,
	PHASE_LABEL,
	progressValue,
	type UploadItem,
} from "@/components/image-upload";
import { Button } from "@/components/ui/button";
import { FilePicker } from "@/components/ui/file-picker";
import { Progress } from "@/components/ui/progress";
import { type AlbumOrder, createAttachQueue } from "@/lib/attach-queue";
import { downscaleImage } from "@/lib/downscale-image";
import { waitUntilReady } from "@/lib/poll";
import { uploadWithProgress } from "@/lib/upload-request";

// Two photos at once keep a phone busy without splitting a weak signal across
// many stalled requests.
const CONCURRENCY = 2;

interface BatchItem extends UploadItem {
	assetId: string | null;
	// Whether `onUploaded` has taken the finished photo.
	attach: "idle" | "pending" | "done" | "failed";
}

// Picks many photos (the camera too, on a phone), shrinks and uploads them two
// at a time with a progress bar each. Each photo is handed to `onUploaded` as
// soon as it is ready, one call at a time, so a stalled photo holds back no
// other and a lost signal loses none that finished. A photo that failed to
// upload, or that `onUploaded` refused, offers "Coba lagi".
export function PhotoBatchUpload({
	onUploaded,
	onReorder,
}: Readonly<{
	onUploaded: (assetId: string) => Promise<unknown>;
	// Called to put attached photos back in the order they were picked (not
	// the order they got ready).
	onReorder: (order: AlbumOrder) => Promise<unknown>;
}>) {
	const [items, setItems] = useState<BatchItem[]>([]);
	// The truth between renders.
	const all = useRef<BatchItem[]>([]);
	const queue = useRef<BatchItem[]>([]);
	const active = useRef(0);
	const nextKey = useRef(0);
	const alive = useRef(true);
	const abort = useRef<AbortController | null>(null);
	const onUploadedRef = useRef(onUploaded);
	onUploadedRef.current = onUploaded;
	const onReorderRef = useRef(onReorder);
	onReorderRef.current = onReorder;

	const patch = useCallback((key: number, change: Partial<BatchItem>) => {
		if (!alive.current) return;
		all.current = all.current.map((item) =>
			item.key === key ? { ...item, ...change } : item,
		);
		setItems(all.current);
	}, []);

	// Outlives the screen: a photo that finished is attached, and the pick
	// order kept, even if the admin has left meanwhile.
	const attachQueue = useRef<ReturnType<typeof createAttachQueue> | null>(null);
	attachQueue.current ??= createAttachQueue({
		attach: (assetId) => onUploadedRef.current(assetId),
		reorder: (order) => onReorderRef.current(order),
		onSettled: (key, error) =>
			patch(
				key,
				error === null
					? { attach: "done", error: null }
					: { attach: "failed", error: errorText(error) },
			),
	});

	useEffect(() => {
		alive.current = true;
		abort.current = new AbortController();
		return () => {
			alive.current = false;
			queue.current = [];
			abort.current?.abort();
			attachQueue.current?.abandon();
		};
	}, []);

	const process = useCallback(
		async (item: BatchItem) => {
			const signal = abort.current?.signal;
			if (!signal || signal.aborted) return;
			try {
				patch(item.key, { phase: "resizing", error: null });
				const blob = await downscaleImage(item.file);
				patch(item.key, { phase: "uploading", fraction: 0 });
				const created = await uploadWithProgress(
					blob,
					item.file.name,
					"image",
					{
						signal,
						onProgress: (fraction) => patch(item.key, { fraction }),
					},
				);
				patch(item.key, { phase: "processing" });
				const asset = await waitUntilReady(
					created,
					(limit) => getMedia(created.id, { signal: limit }),
					{ signal },
				);
				// The queue has given the photo up already.
				if (signal.aborted) return;
				if (asset.status === "ready") {
					patch(item.key, {
						phase: "ready",
						assetId: asset.id,
						attach: "pending",
					});
					attachQueue.current?.push({ key: item.key, assetId: asset.id });
				} else {
					patch(item.key, { phase: "failed", error: FAILED });
					attachQueue.current?.fail(item.key);
				}
			} catch (error) {
				if (signal.aborted) return;
				patch(item.key, { phase: "failed", error: errorText(error) });
				attachQueue.current?.fail(item.key);
			}
		},
		[patch],
	);

	const pump = useCallback(() => {
		while (active.current < CONCURRENCY && queue.current.length > 0) {
			const next = queue.current.shift();
			if (!next) break;
			active.current += 1;
			void process(next).finally(() => {
				active.current -= 1;
				if (!alive.current) return;
				pump();
			});
		}
	}, [process]);

	function add(files: File[]) {
		const added = files.map<BatchItem>((file) => ({
			key: nextKey.current++,
			file,
			phase: "queued",
			fraction: 0,
			error: null,
			assetId: null,
			attach: "idle",
		}));
		all.current = [...all.current, ...added];
		setItems(all.current);
		queue.current.push(...added);
		for (const item of added) attachQueue.current?.add(item.key);
		pump();
	}

	function retry(item: BatchItem) {
		if (item.assetId && item.attach === "failed") {
			// Only the attaching failed; the photo is up.
			patch(item.key, { attach: "pending", error: null });
			attachQueue.current?.push({ key: item.key, assetId: item.assetId });
			return;
		}
		patch(item.key, { phase: "queued", error: null });
		attachQueue.current?.add(item.key);
		queue.current.push({ ...item, phase: "queued", error: null });
		pump();
	}

	// Once a photo stands in the album below, its row here has said its piece.
	const shown = items.filter((item) => item.attach !== "done");
	const finished = items.length - shown.length;

	return (
		<div className="flex flex-col gap-3">
			<FilePicker
				accept="image/*"
				multiple
				onFiles={add}
				variant="outline"
				size="lg"
				className="h-11 w-full sm:w-auto"
			>
				<ImagePlusIcon />
				Tambah foto
			</FilePicker>
			{finished > 0 ? (
				<p role="status" className="flex items-center gap-2 text-sm">
					<CheckCircle2Icon
						aria-hidden="true"
						className="size-4 text-primary"
					/>
					{finished} foto ditambahkan ke album.
				</p>
			) : null}
			{shown.length > 0 ? (
				<ul className="flex flex-col gap-3" aria-live="polite">
					{shown.map((item) => (
						<li
							key={item.key}
							className="flex flex-col gap-1.5 text-sm/relaxed"
						>
							<div className="flex items-center justify-between gap-2">
								<span className="min-w-0 truncate">{item.file.name}</span>
								<span className="flex shrink-0 items-center gap-1 text-muted-foreground">
									{item.phase === "ready" && item.attach === "done" ? (
										<CheckCircle2Icon className="size-4 text-primary" />
									) : null}
									{item.phase === "ready" && item.attach === "failed"
										? null
										: item.phase === "ready" && item.attach === "pending"
											? "Menambahkan ke album…"
											: PHASE_LABEL[item.phase]}
								</span>
							</div>
							<Progress
								value={progressValue(item)}
								aria-label={`Kemajuan unggah ${item.file.name}`}
							/>
							{item.error ? (
								<div className="flex items-center justify-between gap-2">
									<p role="alert" className="text-destructive">
										{item.error}
									</p>
									<Button
										type="button"
										variant="outline"
										size="sm"
										onClick={() => retry(item)}
									>
										<RotateCcwIcon />
										Coba lagi
									</Button>
								</div>
							) : null}
						</li>
					))}
				</ul>
			) : null}
		</div>
	);
}
