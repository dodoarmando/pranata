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
import { downscaleImage } from "@/lib/downscale-image";
import { waitUntilReady } from "@/lib/poll";
import { uploadWithProgress } from "@/lib/upload-request";

// Two photos at once keep a phone busy without splitting a weak signal across
// many stalled requests.
const CONCURRENCY = 2;

interface BatchItem extends UploadItem {
	assetId: string | null;
	// Handed to `onUploaded` already.
	reported: boolean;
}

// Picks many photos (the camera too, on a phone), shrinks and uploads them two
// at a time with a progress bar each, and hands the ids of the finished ones
// to `onUploaded` in the order picked once the whole batch has ended. A failed
// photo offers "Coba lagi"; its retry is a batch of its own.
export function PhotoBatchUpload({
	onUploaded,
}: Readonly<{ onUploaded: (assetIds: string[]) => void }>) {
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

	useEffect(() => {
		alive.current = true;
		abort.current = new AbortController();
		return () => {
			alive.current = false;
			queue.current = [];
			abort.current?.abort();
		};
	}, []);

	const patch = useCallback((key: number, change: Partial<BatchItem>) => {
		if (!alive.current) return;
		all.current = all.current.map((item) =>
			item.key === key ? { ...item, ...change } : item,
		);
		setItems(all.current);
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
					() => getMedia(created.id, { signal }),
					{ signal },
				);
				if (signal.aborted) return;
				if (asset.status === "ready") {
					patch(item.key, { phase: "ready", assetId: asset.id });
				} else {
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
				if (active.current > 0 || queue.current.length > 0) return;
				// The batch has ended: the finished photos, in the order picked.
				const done = all.current.filter(
					(item) => item.phase === "ready" && !item.reported && item.assetId,
				);
				if (done.length === 0) return;
				for (const item of done) patch(item.key, { reported: true });
				onUploadedRef.current(
					done.flatMap((item) => (item.assetId ? [item.assetId] : [])),
				);
			});
		}
	}, [process, patch]);

	function add(files: File[]) {
		const added = files.map<BatchItem>((file) => ({
			key: nextKey.current++,
			file,
			phase: "queued",
			fraction: 0,
			error: null,
			assetId: null,
			reported: false,
		}));
		all.current = [...all.current, ...added];
		setItems(all.current);
		queue.current.push(...added);
		pump();
	}

	function retry(item: BatchItem) {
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
									{item.phase === "ready" ? (
										<CheckCircle2Icon className="size-4 text-primary" />
									) : null}
									{PHASE_LABEL[item.phase]}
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
