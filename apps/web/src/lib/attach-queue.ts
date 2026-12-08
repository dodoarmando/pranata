export interface QueuedAttach {
	// The pick order of the photo.
	key: number;
	assetId: string;
}

// Attaches finished photos one call at a time, so the server never sees two
// writes to one Album at once. A photo that finishes while another is being
// attached waits its turn, the earliest pick first; none waits for a photo
// that is still uploading. A failed attach is reported and the queue goes on.
export function createAttachQueue(options: {
	attach: (assetId: string) => Promise<unknown>;
	// `error` is null once attached.
	onSettled: (key: number, error: unknown) => void;
}) {
	const waiting: QueuedAttach[] = [];
	let running = false;

	async function drain() {
		if (running) return;
		running = true;
		try {
			for (let next = waiting.shift(); next; next = waiting.shift()) {
				try {
					await options.attach(next.assetId);
					options.onSettled(next.key, null);
				} catch (error) {
					options.onSettled(next.key, error ?? new Error("attach failed"));
				}
			}
		} finally {
			running = false;
		}
	}

	return {
		// Also how a failed attach is retried.
		push(item: QueuedAttach) {
			waiting.push(item);
			waiting.sort((a, b) => a.key - b.key);
			void drain();
		},
	};
}

// The complete id list that puts a finished batch in the order it was picked,
// after the photos the Album already had (which keep their relative order).
// `current` is what the server holds; `picked` is the batch's attached photos
// in pick order. Null when the Album is already in that order.
export function albumOrderAfterBatch(
	current: string[],
	picked: string[],
): string[] | null {
	const inAlbum = new Set(current);
	const batch = picked.filter((id) => inAlbum.has(id));
	const inBatch = new Set(batch);
	const wanted = [...current.filter((id) => !inBatch.has(id)), ...batch];
	return wanted.every((id, index) => id === current[index]) ? null : wanted;
}
