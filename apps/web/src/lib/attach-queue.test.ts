import { describe, expect, it } from "@rstest/core";
import { albumOrderAfterBatch, createAttachQueue } from "./attach-queue";

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function deferred() {
	let release: () => void = () => {};
	let fail: (error: unknown) => void = () => {};
	const promise = new Promise<void>((resolve, reject) => {
		release = resolve;
		fail = reject;
	});
	return { promise, release, fail };
}

describe("createAttachQueue", () => {
	it("attaches one photo per call, in pick order, never two at once", async () => {
		const calls: string[] = [];
		const gates = new Map<string, ReturnType<typeof deferred>>();
		let inFlight = 0;
		let overlap = false;
		const settled: number[] = [];
		const queue = createAttachQueue({
			attach: async (assetId) => {
				inFlight += 1;
				overlap ||= inFlight > 1;
				calls.push(assetId);
				const gate = deferred();
				gates.set(assetId, gate);
				await gate.promise;
				inFlight -= 1;
			},
			onSettled: (key) => settled.push(key),
		});
		queue.push({ key: 1, assetId: "a" });
		queue.push({ key: 3, assetId: "c" });
		queue.push({ key: 2, assetId: "b" });
		for (const id of ["a", "b", "c"]) {
			await flush();
			gates.get(id)?.release();
		}
		await flush();
		expect(calls).toEqual(["a", "b", "c"]);
		expect(overlap).toBe(false);
		expect(settled).toEqual([1, 2, 3]);
	});

	it("reports a photo as soon as it is attached, not at the end", async () => {
		const settled: number[] = [];
		const slow = deferred();
		const queue = createAttachQueue({
			attach: (assetId) =>
				assetId === "slow" ? slow.promise : Promise.resolve(),
			onSettled: (key) => settled.push(key),
		});
		queue.push({ key: 2, assetId: "quick" });
		await flush();
		expect(settled).toEqual([2]);
		queue.push({ key: 1, assetId: "slow" });
		expect(settled).toEqual([2]);
		slow.release();
	});

	it("keeps going after a failed attach, which can be pushed again", async () => {
		const results: Array<[number, boolean]> = [];
		let broken = true;
		const queue = createAttachQueue({
			attach: async (assetId) => {
				if (assetId === "a" && broken) throw new TypeError("offline");
			},
			onSettled: (key, error) => results.push([key, error === null]),
		});
		queue.push({ key: 1, assetId: "a" });
		queue.push({ key: 2, assetId: "b" });
		await flush();
		expect(results).toEqual([
			[1, false],
			[2, true],
		]);
		broken = false;
		queue.push({ key: 1, assetId: "a" });
		await flush();
		expect(results.at(-1)).toEqual([1, true]);
	});
});

describe("albumOrderAfterBatch", () => {
	it("puts a batch that became ready as 2,1,3 back in pick order after the existing photos", () => {
		// Attached in readiness order: pick 2, pick 1, pick 3.
		const current = ["e1", "e2", "p2", "p1", "p3"];
		expect(albumOrderAfterBatch(current, ["p1", "p2", "p3"])).toEqual([
			"e1",
			"e2",
			"p1",
			"p2",
			"p3",
		]);
	});

	it("asks for nothing when the batch is already in pick order", () => {
		expect(
			albumOrderAfterBatch(["e1", "p1", "p2", "p3"], ["p1", "p2", "p3"]),
		).toBeNull();
	});

	it("leaves out a picked photo that never got attached", () => {
		expect(
			albumOrderAfterBatch(["e1", "p3", "p1"], ["p1", "p2", "p3"]),
		).toEqual(["e1", "p1", "p3"]);
	});
});
