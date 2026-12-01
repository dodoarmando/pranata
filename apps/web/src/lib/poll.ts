import { ApiError } from "@/api/fetcher";

export const POLL_TIMEOUT_MS = 2 * 60 * 1000;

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

// Polls `read` until the item leaves "pending". Dropped connections are
// retried (the signal on a phone comes and goes); an API problem is not. An
// aborted signal returns whatever was last seen.
export async function waitUntilReady<T extends { status: string }>(
	first: T,
	read: () => Promise<T>,
	opts: {
		signal?: AbortSignal;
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
		try {
			item = await read();
			offline = false;
		} catch (error) {
			if (signal?.aborted) return item;
			if (error instanceof ApiError) throw error;
			offline = true;
		}
	}
	return item;
}
