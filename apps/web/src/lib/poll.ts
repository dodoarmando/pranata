import { ApiError } from "@/api/fetcher";

export const POLL_TIMEOUT_MS = 2 * 60 * 1000;
// One status read that has not answered by now counts as a dropped connection.
export const READ_TIMEOUT_MS = 15_000;

// 1 s for the first few polls, then backing off to 3 s.
export function pollDelay(attempt: number): number {
	if (attempt < 3) return 1000;
	if (attempt < 6) return 2000;
	return 3000;
}

// The connection stayed down until the timeout.
export class PollGaveUp extends Error {
	constructor() {
		super("polling gave up after network errors");
		this.name = "PollGaveUp";
	}
}

// The server kept answering, but the job did not finish in time.
export class PollTimedOut extends Error {
	constructor() {
		super("polling timed out");
		this.name = "PollTimedOut";
	}
}

export function sleepUnlessAborted(
	ms: number,
	signal?: AbortSignal,
): Promise<void> {
	return new Promise<void>((resolve) => {
		const timer = setTimeout(resolve, ms);
		signal?.addEventListener(
			"abort",
			() => {
				clearTimeout(timer);
				resolve();
			},
			{ once: true },
		);
	});
}

// One signal that fires when either does. `AbortSignal.any` is Chrome 116 /
// Safari 17.4 and later, older browsers get the hand-made version.
function either(
	a: AbortSignal,
	b: AbortSignal,
): {
	signal: AbortSignal;
	release: () => void;
} {
	if (typeof AbortSignal.any === "function") {
		return { signal: AbortSignal.any([a, b]), release: () => {} };
	}
	const controller = new AbortController();
	const fire = () => controller.abort();
	if (a.aborted || b.aborted) fire();
	a.addEventListener("abort", fire, { once: true });
	b.addEventListener("abort", fire, { once: true });
	return {
		signal: controller.signal,
		release: () => {
			a.removeEventListener("abort", fire);
			b.removeEventListener("abort", fire);
		},
	};
}

// Settles with `read`, or rejects when `signal` fires, even if `read` ignores
// the signal and hangs.
function bounded<T>(
	read: (signal: AbortSignal) => Promise<T>,
	signal: AbortSignal,
): Promise<T> {
	return new Promise<T>((resolve, reject) => {
		const fail = () => reject(new TypeError("status read timed out"));
		if (signal.aborted) return fail();
		signal.addEventListener("abort", fail, { once: true });
		read(signal)
			.then(resolve, reject)
			.finally(() => signal.removeEventListener("abort", fail));
	});
}

// Polls `read` until the item leaves "pending". Dropped connections are
// retried (the signal on a phone comes and goes); an API problem is not. An
// aborted signal returns whatever was last seen.
export async function waitUntilReady<T extends { status: string }>(
	first: T,
	read: (signal?: AbortSignal) => Promise<T>,
	opts: {
		signal?: AbortSignal;
		readTimeoutMs?: number;
		sleep?: (ms: number, signal?: AbortSignal) => Promise<void>;
		now?: () => number;
		timeoutMs?: number;
	} = {},
): Promise<T> {
	const {
		signal,
		sleep = sleepUnlessAborted,
		now = Date.now,
		timeoutMs = POLL_TIMEOUT_MS,
		readTimeoutMs = READ_TIMEOUT_MS,
	} = opts;
	let item = first;
	let offline = false;
	const started = now();
	for (let attempt = 0; item.status === "pending"; attempt++) {
		if (signal?.aborted) return item;
		if (now() - started > timeoutMs) {
			throw offline ? new PollGaveUp() : new PollTimedOut();
		}
		await sleep(pollDelay(attempt), signal);
		if (signal?.aborted) return item;
		let release = () => {};
		try {
			const limit = AbortSignal.timeout(readTimeoutMs);
			let combined = limit;
			if (signal) {
				const both = either(signal, limit);
				combined = both.signal;
				release = both.release;
			}
			item = await bounded(read, combined);
			offline = false;
		} catch (error) {
			if (signal?.aborted) return item;
			if (error instanceof ApiError) throw error;
			offline = true;
		} finally {
			release();
		}
	}
	return item;
}
