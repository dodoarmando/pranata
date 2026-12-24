import { CheckCircle2Icon, ImagePlusIcon, RotateCcwIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { errorCode } from "@/api/fetcher";
import { getMedia } from "@/api/generated/media/media";
import type { MediaAsset } from "@/api/generated/model";
import { Button } from "@/components/ui/button";
import { FilePicker } from "@/components/ui/file-picker";
import { Progress } from "@/components/ui/progress";
import { downscaleImage } from "@/lib/downscale-image";
import { messageFor } from "@/lib/errors";
import { PollGaveUp, PollTimedOut, waitUntilReady } from "@/lib/poll";
import { UploadTimeout, uploadWithProgress } from "@/lib/upload-request";
import { useReportUpload } from "@/lib/uploads";

export type Phase =
	| "queued"
	| "resizing"
	| "uploading"
	| "processing"
	| "ready"
	| "failed";

export interface UploadItem {
	key: number;
	file: File;
	phase: Phase;
	// Share of the request body sent so far, 0 to 1.
	fraction: number;
	error: string | null;
}

export const PHASE_LABEL: Record<Phase, string> = {
	queued: "Menunggu",
	resizing: "Mengecilkan foto…",
	uploading: "Mengunggah…",
	processing: "Memproses…",
	ready: "Selesai",
	failed: "Gagal",
};

// The bar fills 15 to 75 while the bytes go up, in step with the real fraction.
const UPLOAD_FROM = 15;
const UPLOAD_SPAN = 60;

export function progressValue(item: UploadItem): number {
	switch (item.phase) {
		case "queued":
		case "failed":
			return 0;
		case "resizing":
			return UPLOAD_FROM;
		case "uploading":
			return Math.round(UPLOAD_FROM + item.fraction * UPLOAD_SPAN);
		case "processing":
			return UPLOAD_FROM + UPLOAD_SPAN;
		case "ready":
			return 100;
	}
}

const OFFLINE = "Koneksi terputus. Periksa sinyal lalu coba lagi.";
const NOT_READY =
	"Foto belum selesai diproses setelah 2 menit. Coba lagi beberapa saat lagi.";
export const FAILED = "Foto gagal diproses. Coba foto lain.";

export function errorText(error: unknown): string {
	if (error instanceof UploadTimeout) return messageFor("upload_timeout");
	if (error instanceof PollGaveUp) return messageFor("upload_poll_gave_up");
	if (error instanceof PollTimedOut) return NOT_READY;
	const code = errorCode(error);
	return code ? messageFor(code) : OFFLINE;
}

export function ImageUpload({
	onUploaded,
	multiple = true,
	label = "Pilih foto",
}: Readonly<{
	onUploaded: (asset: MediaAsset) => void;
	multiple?: boolean;
	label?: string;
}>) {
	const [items, setItems] = useState<UploadItem[]>([]);
	const queue = useRef<UploadItem[]>([]);
	const running = useRef(false);
	const nextKey = useRef(0);
	const alive = useRef(true);
	const abort = useRef<AbortController | null>(null);
	const onUploadedRef = useRef(onUploaded);
	onUploadedRef.current = onUploaded;

	useEffect(() => {
		alive.current = true;
		abort.current = new AbortController();
		return () => {
			// Unmounting (e.g. the insert dialog closing) cancels in-flight
			// requests and drops files that were still queued.
			alive.current = false;
			queue.current = [];
			abort.current?.abort();
		};
	}, []);

	useReportUpload(
		items.some((item) => item.phase !== "ready" && item.phase !== "failed"),
	);

	const patch = useCallback((key: number, change: Partial<UploadItem>) => {
		if (!alive.current) return;
		setItems((all) =>
			all.map((item) => (item.key === key ? { ...item, ...change } : item)),
		);
	}, []);

	const process = useCallback(
		async (item: UploadItem) => {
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
				if (signal.aborted) return;
				if (asset.status === "failed") {
					patch(item.key, { phase: "failed", error: FAILED });
					return;
				}
				if (asset.status === "ready") {
					patch(item.key, { phase: "ready" });
					onUploadedRef.current(asset);
				}
			} catch (error) {
				if (signal.aborted) return;
				patch(item.key, { phase: "failed", error: errorText(error) });
			}
		},
		[patch],
	);

	// Files go up one at a time so a slow connection is not split across many
	// requests that would all stall.
	const drain = useCallback(async () => {
		if (running.current) return;
		running.current = true;
		try {
			for (
				let next = queue.current.shift();
				next;
				next = queue.current.shift()
			) {
				await process(next);
			}
		} finally {
			running.current = false;
		}
	}, [process]);

	function add(files: File[]) {
		const added = files.map<UploadItem>((file) => ({
			key: nextKey.current++,
			file,
			phase: "queued",
			fraction: 0,
			error: null,
		}));
		setItems((all) => [...all, ...added]);
		queue.current.push(...added);
		void drain();
	}

	function retry(item: UploadItem) {
		patch(item.key, { phase: "queued", error: null });
		queue.current.push(item);
		void drain();
	}

	return (
		<div className="flex flex-col gap-3">
			<FilePicker
				accept="image/*"
				multiple={multiple}
				onFiles={add}
				variant="outline"
				size="lg"
				className="h-11 w-full sm:w-auto"
			>
				<ImagePlusIcon />
				{label}
			</FilePicker>
			{items.length > 0 ? (
				<ul className="flex flex-col gap-3" aria-live="polite">
					{items.map((item) => (
						<li
							key={item.key}
							className="flex flex-col gap-1.5 text-sm/relaxed"
						>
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
