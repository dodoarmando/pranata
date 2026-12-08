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
import { createAttachQueue } from "@/lib/attach-queue";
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
	onBatchDone,
}: Readonly<{
	onUploaded: (assetId: string) => Promise<unknown>;
	// Called when every photo of a batch has settled, with the ones that were
	// attached in the order they were picked (not the order they got ready).
	onBatchDone?: (assetIds: string[]) => Promise<unknown>;
}>) {
	const [items, setItems] = useState<BatchItem[]>([]);
	// The truth between renders: the end of a batch is decided from it.
	const all = useRef<BatchItem[]>([]);
	const queue = useRef<BatchItem[]>([]);
	const active = useRef(0);
	const nextKey = useRef(0);
	const alive = useRef(true);
	const abort = useRef<AbortController | null>(null);
	const onUploadedRef = useRef(onUploaded);
	onUploadedRef.current = onUploaded;
	const onBatchDoneRef = useRef(onBatchDone);
	onBatchDoneRef.current = onBatchDone;
	// Photos already counted in a finished batch.
	const reported = useRef(new Set<number>());

	useEffect(() => {
		alive.current = true;
		abort.current = new AbortController();
		return () => {
			alive.current = false;
			queue.current = [];
			abort.current?.abort();
		};
	}, []);

	useEffect(() => {
		const open = items.filter((item) => !reported.current.has(item.key));
		const settled = open.every(
			(item) =>
				item.phase === "failed" ||
				(item.phase === "ready" && item.attach !== "pending"),
		);
		if (open.length === 0 || !settled) return;
		for (const item of open) reported.current.add(item.key);
		const attached = open
			.filter((item) => item.attach === "done" && item.assetId)
			.sort((a, b) => a.key - b.key)
			.map((item) => item.assetId as string);
		if (attached.length > 1) void onBatchDoneRef.current?.(attached);
	}, [items]);

	const patch = useCallback((key: number, change: Partial<BatchItem>) => {
		if (!alive.current) return;
		all.current = all.current.map((item) =>
			item.key === key ? { ...item, ...change } : item,
		);
		setItems(all.current);
	}, []);

	// Outlives the screen: a photo that finished is attached even if the
	// admin has left meanwhile.
	const attachQueue = useRef<ReturnType<typeof createAttachQueue> | null>(null);
	attachQueue.current ??= createAttachQueue({
		attach: (assetId) => onUploadedRef.current(assetId),
		onSettled: (key, error) =>
			patch(
				key,
				error === null
					? { attach: "done", error: null }
					: { attach: "failed", error: errorText(error) },
			),
	});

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
				if (asset.status === "ready") {
					patch(item.key, {
						phase: "ready",
						assetId: asset.id,
						attach: "pending",
					});
					attachQueue.current?.push({ key: item.key, assetId: asset.id });
				} else if (!signal.aborted) {
					patch(item.key, { phase: "failed", error: FAILED });
				}
			} catch (error) {
				if (signal.aborted) return;
				patch(item.key, { phase: "failed", error: errorText(error) });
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
		pump();
	}

	function retry(item: BatchItem) {
		reported.current.delete(item.key);
		if (item.assetId && item.attach === "failed") {
			// Only the attaching failed; the photo is up.
			patch(item.key, { attach: "pending", error: null });
			attachQueue.current?.push({ key: item.key, assetId: item.assetId });
			return;
		}
		patch(item.key, { phase: "queued", error: null });
		queue.current.push({ ...item, phase: "queued", error: null });
		pump();
	}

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
			{items.length > 0 ? (
				<ul className="flex flex-col gap-3" aria-live="polite">
					{items.map((item) => (
						<li key={item.key} className="flex flex-col gap-1.5 text-sm">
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
