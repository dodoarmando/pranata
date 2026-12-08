import { afterEach, describe, expect, it } from "@rstest/core";
import { ApiError } from "@/api/fetcher";
import { PollGaveUp, PollTimedOut, pollDelay, waitUntilReady } from "./poll";

describe("pollDelay", () => {
	it("starts at 1 s and backs off to 3 s", () => {
		expect([0, 1, 2, 3, 5, 6, 40].map(pollDelay)).toEqual([
			1000, 1000, 1000, 2000, 2000, 3000, 3000,
		]);
	});
});

describe("waitUntilReady", () => {
	const pending = { status: "pending" };
	const ready = { status: "ready" };

	function clock() {
		let now = 0;
		return {
			now: () => now,
			sleep: async (ms: number) => {
				now += ms;
			},
		};
	}

	it("rides out network errors and resolves once ready", async () => {
		const answers: Array<() => Promise<{ status: string }>> = [
			() => Promise.reject(new TypeError("offline")),
			() => Promise.reject(new TypeError("offline")),
			() => Promise.resolve(ready),
		];
		const result = await waitUntilReady(
			pending,
			() => (answers.shift() as () => Promise<{ status: string }>)(),
			clock(),
		);
		expect(result).toBe(ready);
	});

	it("gives up when the network stays down until the timeout", async () => {
		await expect(
			waitUntilReady(
				pending,
				() => Promise.reject(new TypeError("offline")),
				clock(),
			),
		).rejects.toBeInstanceOf(PollGaveUp);
	});

	it("times out plainly when the server just keeps saying pending", async () => {
		await expect(
			waitUntilReady(pending, () => Promise.resolve(pending), clock()),
		).rejects.toBeInstanceOf(PollTimedOut);
	});

	it("rethrows an API problem instead of retrying it", async () => {
		const problem = new ApiError(404, {
			code: "media_not_found",
			status: 404,
			title: "x",
			type: "x",
		});
		await expect(
			waitUntilReady(pending, () => Promise.reject(problem), clock()),
		).rejects.toBe(problem);
	});

	it("bounds a read that never answers and tries again", async () => {
		const answers: Array<
			(signal?: AbortSignal) => Promise<{ status: string }>
		> = [() => new Promise(() => {}), () => Promise.resolve(ready)];
		const result = await waitUntilReady(
			pending,
			(signal) =>
				(
					answers.shift() as (
						signal?: AbortSignal,
					) => Promise<{ status: string }>
				)(signal),
			{ ...clock(), readTimeoutMs: 20 },
		);
		expect(result).toBe(ready);
	});

	it("aborts the signal of a read that hangs", async () => {
		const seen: AbortSignal[] = [];
		const answers = [() => new Promise<{ status: string }>(() => {})];
		await waitUntilReady(
			pending,
			(signal) => {
				if (signal) seen.push(signal);
				return (answers.shift() ?? (() => Promise.resolve(ready)))();
			},
			{ ...clock(), readTimeoutMs: 20 },
		);
		expect(seen[0]?.aborted).toBe(true);
		expect(seen[1]?.aborted).toBe(false);
	});
});

describe("waitUntilReady without AbortSignal.any", () => {
	const pending = { status: "pending" };
	const ready = { status: "ready" };
	const original = AbortSignal.any;
	const clock = () => {
		let now = 0;
		return {
			now: () => now,
			sleep: async (ms: number) => {
				now += ms;
			},
		};
	};

	function withoutAny() {
		(AbortSignal as { any?: unknown }).any = undefined;
	}

	afterEach(() => {
		AbortSignal.any = original;
	});

	it("still resolves a read when a signal is given", async () => {
		withoutAny();
		const result = await waitUntilReady(pending, () => Promise.resolve(ready), {
			...clock(),
			signal: new AbortController().signal,
		});
		expect(result).toBe(ready);
	});

	it("still bounds a read that never answers", async () => {
		withoutAny();
		const answers = [
			() => new Promise<{ status: string }>(() => {}),
			() => Promise.resolve(ready),
		];
		const result = await waitUntilReady(
			pending,
			() => (answers.shift() as () => Promise<{ status: string }>)(),
			{
				...clock(),
				readTimeoutMs: 20,
				signal: new AbortController().signal,
			},
		);
		expect(result).toBe(ready);
	});

	it("still stops polling when the caller aborts", async () => {
		withoutAny();
		const controller = new AbortController();
		let reads = 0;
		const result = await waitUntilReady(
			pending,
			() => {
				reads += 1;
				controller.abort();
				return new Promise<{ status: string }>(() => {});
			},
			{ ...clock(), signal: controller.signal },
		);
		expect(result).toBe(pending);
		expect(reads).toBe(1);
	});
});
