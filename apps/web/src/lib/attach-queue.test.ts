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

	it("keeps going after a rejected reorder", async () => {
		const attached: string[] = [];
		const reorder = deferred();
		const queue = createAttachQueue({
			attach: async (assetId) => {
				attached.push(assetId);
			},
			onSettled: () => {},
			reorder: () => reorder.promise,
		});
		queue.add(1);
		queue.add(2);
		queue.push({ key: 1, assetId: "a" });
		queue.push({ key: 2, assetId: "b" });
		await flush();
		// Picked while the reorder is on its way.
		queue.push({ key: 3, assetId: "c" });
		reorder.fail(new TypeError("offline"));
		await flush();
		expect(attached).toEqual(["a", "b", "c"]);
	});
});

// An Album on the server, and the queue that fills it.
function album(...broken: string[]) {
	const server = {
		photos: [] as string[],
		broken: new Set(broken),
		reorders: 0,
	};
	const queue = createAttachQueue({
		attach: async (assetId) => {
			if (server.broken.has(assetId)) throw new TypeError("offline");
			server.photos.push(assetId);
		},
		onSettled: () => {},
		reorder: async (order) => {
			server.reorders += 1;
			server.photos = order(server.photos) ?? server.photos;
		},
	});
	const pick = (...keys: number[]) => {
		for (const key of keys) queue.add(key);
	};
	const ready = (...keys: number[]) => {
		for (const key of keys) queue.push({ key, assetId: `p${key}` });
	};
	return { server, queue, pick, ready };
}

describe("pick order", () => {
	it("a retried photo keeps its pick position", async () => {
		const { server, pick, ready } = album("p2");
		pick(1, 2, 3);
		ready(3, 1, 2);
		await flush();
		expect(server.photos).toEqual(["p1", "p3"]);

		// A retry that fails again changes nothing.
		ready(2);
		await flush();
		expect(server.photos).toEqual(["p1", "p3"]);

		server.broken.clear();
		ready(2);
		await flush();
		expect(server.photos).toEqual(["p1", "p2", "p3"]);
	});

	it("puts a retried first pick before the nearest later one", async () => {
		const { server, pick, ready } = album("p1");
		server.photos = ["old"];
		pick(1, 2, 3);
		ready(1, 2, 3);
		await flush();
		server.broken.clear();
		ready(1);
		await flush();
		expect(server.photos).toEqual(["old", "p1", "p2", "p3"]);
	});

	it("leaves a retried photo at the end when its batch is gone", async () => {
		const { server, pick, ready } = album("p2");
		pick(1, 2);
		ready(1, 2);
		await flush();
		server.photos = ["other"];
		server.broken.clear();
		ready(2);
		await flush();
		expect(server.photos).toEqual(["other", "p2"]);
	});

	it("moves only the retried photo, keeping a move made by hand", async () => {
		const { server, pick, ready } = album("p2");
		pick(1, 2, 3, 4);
		ready(1, 2, 3, 4);
		await flush();
		server.photos = ["p4", "p1", "p3"];
		server.broken.clear();
		ready(2);
		await flush();
		expect(server.photos).toEqual(["p4", "p1", "p2", "p3"]);
	});

	it("places a photo whose upload was retried after its batch", async () => {
		const { server, queue, pick, ready } = album();
		pick(1, 2, 3);
		queue.fail(2);
		ready(3, 1);
		await flush();
		expect(server.photos).toEqual(["p1", "p3"]);
		queue.add(2);
		ready(2);
		await flush();
		expect(server.photos).toEqual(["p1", "p2", "p3"]);
	});

	it("orders two picks together while the first still runs", async () => {
		const { server, pick, ready } = album();
		pick(1, 2);
		ready(2);
		await flush();
		pick(3);
		ready(3, 1);
		await flush();
		expect(server.photos).toEqual(["p1", "p2", "p3"]);
		expect(server.reorders).toBe(1);
	});

	it("names a file picked twice only once in the new order", async () => {
		const sent: string[][] = [];
		// The server holds each photo once, however often it is attached.
		let photos: string[] = [];
		const queue = createAttachQueue({
			attach: async (assetId) => {
				if (!photos.includes(assetId)) photos.push(assetId);
			},
			onSettled: () => {},
			reorder: async (order) => {
				const wanted = order(photos);
				if (!wanted) return;
				sent.push(wanted);
				photos = wanted;
			},
		});
		for (const key of [1, 2, 3]) queue.add(key);
		// Picks 1 and 3 are one file; 2 is uploaded last.
		queue.push({ key: 1, assetId: "x" });
		queue.push({ key: 3, assetId: "x" });
		await flush();
		queue.push({ key: 2, assetId: "y" });
		await flush();
		// Already in pick order, the repeat aside: nothing to send.
		expect(sent).toEqual([]);
		expect(photos).toEqual(["x", "y"]);
	});

	it("reorders once when an abandoned batch has attached", async () => {
		const { server, queue, pick, ready } = album();
		// 3 is still uploading, 4 still waits for its turn.
		pick(1, 2, 3, 4);
		ready(2, 1);
		queue.abandon();
		await flush();
		expect(server.photos).toEqual(["p1", "p2"]);
		expect(server.reorders).toBe(1);
	});

	it("reorders an abandoned batch whose attaches had finished", async () => {
		const { server, queue, pick, ready } = album();
		pick(1, 2, 3);
		ready(2);
		await flush();
		ready(1);
		await flush();
		expect(server.reorders).toBe(0);
		queue.abandon();
		await flush();
		expect(server.photos).toEqual(["p1", "p2"]);
		expect(server.reorders).toBe(1);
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
