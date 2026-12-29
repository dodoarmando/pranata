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
});
const gone = monthDetail({
	line: monthLine({ ended: true, state: "sent", sent_on: "2027-01-05" }),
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
	sent(answering(error, now, shut), input, shut);
const DAY: SendInput = { sent_on: "2027-01-05" };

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

it("does not send a month that changed since it was shown", async () => {
	// Reopened, or reopened and closed with other figures.
	for (const now of [open, { ...shut, total: otherTotal.total }]) {
		const attempt = answering(null, undefined, now);
		expect(await sent(attempt, DAY, shut)).toBe("changed");
		expect(attempt.sends).toBe(0);
	}
	const attempt = answering(null, undefined, gone);
	expect(await sent(attempt, { sent_on: "2027-01-07" }, shut)).toBe("already");
	expect(attempt.sends).toBe(0);
});

it("sends nothing when the month cannot be read first", async () => {
	const attempt = answering(null);
	await expect(closed(attempt, open)).rejects.toBeInstanceOf(TypeError);
	await expect(sent(attempt, DAY, shut)).rejects.toBeInstanceOf(TypeError);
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
	const input = { sent_on: "2027-01-05", note: " Diantar ke kecamatan " };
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
	const other = { sent_on: "2027-01-07", note: "Diantar ke kecamatan" };
	expect(await send(error, gone, other)).toBe("already");
	expect(await send(error, gone)).toBe("already");
});

it("passes every other refusal on without reading again", async () => {
	const busy = refusal(503, "print_busy");
	await expect(close(busy, shut)).rejects.toBe(busy);
	const date = refusal(422, "sent_date_invalid");
	await expect(send(date, gone)).rejects.toBe(date);
});
