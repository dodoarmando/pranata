import { describe, expect, it } from "@rstest/core";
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
});
