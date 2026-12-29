import { expect, it } from "@rstest/core";
import { ApiError } from "@/api/fetcher";
import type { MonthDetail, SendInput } from "@/api/generated/model";
import { closed, reopened, sent } from "./month-change";
import { counts, four, monthDetail, monthLine } from "./month-fixture";

const refusal = (status: number, code: string) =>
	new ApiError(status, { type: "about:blank", title: "", status, code });
const LOST = new TypeError("Failed to fetch");

const open = monthDetail({ line: monthLine({ ended: true, can: ["close"] }) });
const shut = monthDetail({
	line: monthLine({ ended: true, state: "closed", can: ["reopen", "send"] }),
	closed_at: "2027-01-02T03:00:00.000001Z",
});
const gone = monthDetail({
	line: monthLine({ ended: true, state: "sent", sent_on: "2027-01-05" }),
	closed_at: "2027-01-02T03:00:00.000001Z",
	sent_note: "Diantar ke kecamatan",
});

/**
 * What answers: `error` to the change, and then `now` to who reads again.
 * With `before`, the first read finds that, ahead of the change.
 */
function answering(error: unknown, now?: MonthDetail, before?: MonthDetail) {
	const attempt = {
		sends: 0,
		send: async () => {
			attempt.sends += 1;
			if (error) throw error;
		},
		read: async () => {
			const first = before;
			before = undefined;
			const month = first ?? now;
			if (!month) throw new TypeError("Failed to fetch");
			return month;
		},
	};
	return attempt;
}

// The month as the dialog showed it, and unchanged when it was pressed.
const close = (error: unknown, now?: MonthDetail) =>
	closed(answering(error, now, open), open);
const send = (error: unknown, now?: MonthDetail, input = DAY) =>
	sent(answering(error, now), input);
const DAY: SendInput = {
	sent_on: "2027-01-05",
	closed_at: "2027-01-02T03:00:00.000001Z",
};

it("closes, reopens and sends", async () => {
	expect(await close(null)).toBe("done");
	expect(await reopened(answering(null))).toBe("done");
	expect(await send(null)).toBe("done");
});

const otherTotal = { ...open, total: counts({ born: four(9) }) };
const otherRows = {
	...open,
	rows: [{ id: "h1", name: "Mawar", counts: counts(), notes: ["1 lahir"] }],
};

it("does not close a month that changed since it was shown", async () => {
	for (const now of [otherTotal, otherRows]) {
		const attempt = answering(null, undefined, now);
		expect(await closed(attempt, open)).toBe("changed");
		expect(attempt.sends).toBe(0);
	}
	const attempt = answering(null, undefined, shut);
	expect(await closed(attempt, open)).toBe("already");
	expect(attempt.sends).toBe(0);
});

it("says that a month is not the closed one that was shown", async () => {
	// Closed again, with whatever figures, or only reopened.
	const again = { ...shut, closed_at: "2027-01-04T03:00:00Z" };
	expect(await send(refusal(409, "month_changed"), again)).toBe("changed");
	expect(await send(refusal(409, "month_not_closed"), open)).toBe("changed");
	// Somebody sent it before it could be read again.
	const other = { ...DAY, sent_on: "2027-01-07" };
	expect(await send(refusal(409, "month_changed"), gone, other)).toBe(
		"already",
	);
});

it("closes nothing when the month cannot be read first", async () => {
	const attempt = answering(null);
	await expect(closed(attempt, open)).rejects.toBeInstanceOf(TypeError);
	expect(attempt.sends).toBe(0);
});

it("says that something was recorded while the month was closed", async () => {
	const changed = refusal(409, "month_changed");
	expect(await close(changed, open)).toBe("changed");
	// The same refusal, for a month that is closed by now.
	expect(await close(changed, shut)).toBe("already");
	expect(await close(refusal(409, "month_sent"), gone)).toBe("already");
});

it("reads the month again when an answer was lost", async () => {
	expect(await close(LOST, shut)).toBe("already");
	expect(await reopened(answering(LOST, open))).toBe("done");
	const input = { ...DAY, note: " Diantar ke kecamatan " };
	expect(await send(LOST, gone, input)).toBe("done");
	// What a proxy says when it gave up waiting is no answer either.
	expect(await close(new ApiError(504, null), shut)).toBe("already");
});

it("fails when the month is as it was, or cannot be read", async () => {
	await expect(close(LOST, open)).rejects.toBe(LOST);
	await expect(reopened(answering(LOST, shut))).rejects.toBe(LOST);
	await expect(send(LOST, shut)).rejects.toBe(LOST);
	await expect(close(LOST)).rejects.toBe(LOST);
});

it("does not take a colleague's sending for one's own", async () => {
	const error = refusal(409, "month_sent");
	const own = { ...DAY, note: "Diantar ke kecamatan" };
	for (const other of [
		DAY,
		{ ...own, sent_on: "2027-01-07" },
		// The same words, about a month that was closed again.
		{ ...own, closed_at: "2027-01-01T03:00:00Z" },
	]) {
		expect(await send(error, gone, other)).toBe("already");
	}
	expect(await send(error, gone, own)).toBe("done");
});

it("passes every other refusal on without reading again", async () => {
	const busy = refusal(503, "print_busy");
	await expect(close(busy, shut)).rejects.toBe(busy);
	const date = refusal(422, "sent_date_invalid");
	await expect(send(date, gone)).rejects.toBe(date);
});
