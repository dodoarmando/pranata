export interface QueuedAttach {
	// The pick order of the photo.
	key: number;
	assetId: string;
}

// The new order of an Album's photo ids, from the ones the server holds; null
// when nothing has to move.
export type AlbumOrder = (current: string[]) => string[] | null;

// A photo picked while the latest batch is still running joins it. Once all of
// a batch are attached or given up it is done, and only a retry touches it.
interface Batch {
	keys: number[];
	done: boolean;
}

interface Photo {
	batch: Batch;
	// Neither attached nor given up yet.
	open: boolean;
	// Waiting for its attach, or being attached.
	queued: boolean;
	assetId: string | null;
}

// Attaches finished photos one call at a time, so the server never sees two
// writes to one Album at once. A photo that finishes while another is being
// attached waits its turn, the earliest pick first; none waits for a photo
// that is still uploading. A failed attach is reported and the queue goes on.
//
// It also keeps the pick order: a batch is put in order once it is done, and a
// photo retried after that is put back beside its neighbours. All of it is
// plain state, so it finishes after the screen has gone.
export function createAttachQueue(options: {
	attach: (assetId: string) => Promise<unknown>;
	// `error` is null once attached.
	onSettled: (key: number, error: unknown) => void;
	reorder?: (order: AlbumOrder) => Promise<unknown>;
}) {
	const photos = new Map<number, Photo>();
	let batch: Batch | null = null;
	const waiting: QueuedAttach[] = [];
	const orders: AlbumOrder[] = [];
	let running = false;

	async function drain() {
		if (running) return;
		running = true;
		try {
			for (;;) {
				const order = orders.shift();
				if (order) {
					// The caller reports a failure; the photos stay attached.
					await options.reorder?.(order).catch(() => {});
					continue;
				}
				const next = waiting.shift();
				if (!next) break;
				try {
					await options.attach(next.assetId);
					options.onSettled(next.key, null);
					settle(next.key, next.assetId);
				} catch (error) {
					options.onSettled(next.key, error ?? new Error("attach failed"));
					settle(next.key, null);
				}
			}
		} finally {
			running = false;
		}
	}

	// A photo was picked, or a failed one is being tried again.
	function add(key: number) {
		const known = photos.get(key);
		if (known) {
			known.open = true;
			return;
		}
		if (!batch || batch.done) batch = { keys: [], done: false };
		batch.keys.push(key);
		photos.set(key, { batch, open: true, queued: false, assetId: null });
	}

	// The photo was attached as `assetId`, or given up (null).
	function settle(key: number, assetId: string | null) {
		const photo = photos.get(key);
		if (!photo) return;
		photo.open = false;
		photo.queued = false;
		photo.assetId = assetId;
		const late = photo.batch.done;
		if (!late) {
			if (photo.batch.keys.some((other) => photos.get(other)?.open)) return;
			photo.batch.done = true;
		} else if (!assetId) {
			return;
		}
		// One file picked twice is one photo of the Album: named once in an order.
		const attached = [
			...new Set(
				[...photo.batch.keys]
					.sort((a, b) => a - b)
					.flatMap((other) => photos.get(other)?.assetId ?? []),
			),
		];
		if (attached.length < 2) return;
		orders.push(
			late && assetId
				? (current) => albumOrderAfterRetry(current, attached, assetId)
				: (current) => albumOrderAfterBatch(current, attached),
		);
		void drain();
	}

	return {
		add,
		// Also how a failed attach is retried.
		push(item: QueuedAttach) {
			add(item.key);
			const photo = photos.get(item.key);
			if (photo) photo.queued = true;
			waiting.push(item);
			waiting.sort((a, b) => a.key - b.key);
			void drain();
		},
		// The photo could not be uploaded.
		fail(key: number) {
			settle(key, null);
		},
		// The screen is gone: a photo not yet waiting for its attach never will.
		abandon() {
			for (const [key, photo] of photos) {
				if (photo.open && !photo.queued) settle(key, null);
			}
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

// Puts only the retried photo in place, so photos moved by hand meanwhile stay
// where they are: right after the nearest earlier pick of its batch that is in
// the Album, else right before the nearest later one. `picked` is the batch's
// attached photos in pick order, `retried` among them. Null when it has no such
// neighbour or is already in place.
function albumOrderAfterRetry(
	current: string[],
	picked: string[],
	retried: string,
): string[] | null {
	if (!current.includes(retried)) return null;
	const wanted = current.filter((id) => id !== retried);
	const at = picked.indexOf(retried);
	const here = (id: string) => wanted.includes(id);
	const earlier = picked.slice(0, at).reverse().find(here);
	const later = picked.slice(at + 1).find(here);
	if (earlier) wanted.splice(wanted.indexOf(earlier) + 1, 0, retried);
	else if (later) wanted.splice(wanted.indexOf(later), 0, retried);
	else return null;
	return wanted.every((id, index) => id === current[index]) ? null : wanted;
}
