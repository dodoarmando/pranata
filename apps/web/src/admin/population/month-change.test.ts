import { expect, it } from "@rstest/core";
import { ApiError } from "@/api/fetcher";
import type { MonthDetail } from "@/api/generated/model";
import { closed, reopened, sent } from "./month-change";
import { monthDetail, monthLine } from "./month-fixture";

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

/** What answers: `error` to the change, and then `now` to who reads again. */
const answering = (error: unknown, now?: MonthDetail) => ({
	send: async () => {
		if (error) throw error;
	},
	read: async () => {
		if (!now) throw new TypeError("Failed to fetch");
		return now;
	},
});

it("closes, reopens and sends", async () => {
	const input = { sent_on: "2027-01-05" };
	expect(await closed(answering(null))).toBe("done");
	expect(await reopened(answering(null))).toBe("done");
	expect(await sent(answering(null), input)).toBe("done");
});

it("says that something was recorded while the month was closed", async () => {
	const changed = refusal(409, "month_changed");
	expect(await closed(answering(changed, open))).toBe("changed");
	// The same refusal, for a month that is closed by now.
	expect(await closed(answering(changed, shut))).toBe("already");
	expect(await closed(answering(refusal(409, "month_sent"), gone))).toBe(
		"already",
	);
});

it("reads the month again when an answer was lost", async () => {
	expect(await closed(answering(LOST, shut))).toBe("already");
	expect(await reopened(answering(LOST, open))).toBe("done");
	const input = { sent_on: "2027-01-05", note: " Diantar ke kecamatan " };
	expect(await sent(answering(LOST, gone), input)).toBe("done");
	// What a proxy says when it gave up waiting is no answer either.
	expect(await closed(answering(new ApiError(504, null), shut))).toBe(
		"already",
	);
});

it("fails when the month is as it was, or cannot be read", async () => {
	const input = { sent_on: "2027-01-05" };
	await expect(closed(answering(LOST, open))).rejects.toBe(LOST);
	await expect(reopened(answering(LOST, shut))).rejects.toBe(LOST);
	await expect(sent(answering(LOST, shut), input)).rejects.toBe(LOST);
	await expect(closed(answering(LOST))).rejects.toBe(LOST);
});

it("does not take a colleague's sending for one's own", async () => {
	const error = refusal(409, "month_sent");
	const other = { sent_on: "2027-01-07", note: "Diantar ke kecamatan" };
	expect(await sent(answering(error, gone), other)).toBe("already");
	expect(await sent(answering(error, gone), { sent_on: "2027-01-05" })).toBe(
		"already",
	);
});

it("passes every other refusal on without reading again", async () => {
	const busy = refusal(503, "print_busy");
	await expect(closed(answering(busy, shut))).rejects.toBe(busy);
	const date = refusal(422, "sent_date_invalid");
	await expect(
		sent(answering(date, gone), { sent_on: "2027-01-05" }),
	).rejects.toBe(date);
});
