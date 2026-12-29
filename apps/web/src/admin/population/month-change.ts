import { ApiError } from "@/api/fetcher";
import type { MonthDetail, SendInput } from "@/api/generated/model";

// What became of a change of a month (D-82), also when its answer was lost.

interface Attempt {
	send: () => Promise<void>;
	/** Reads the month as it is now. */
	read: () => Promise<MonthDetail>;
}

/**
 * Sends a change. Without an answer, and after a refusal in `unclear`, the
 * month tells what happened: `judge` returns `null` when it did not.
 */
async function settle<Outcome extends string>(
	{ send, read }: Attempt,
	unclear: readonly string[],
	judge: (month: MonthDetail, refusal: string | null) => Outcome | null,
): Promise<"done" | Outcome> {
	try {
		await send();
		return "done";
	} catch (error) {
		// A proxy that gave up waiting sends no problem: no answer either.
		const refusal =
			error instanceof ApiError && error.problem ? error.code : null;
		const lost =
			refusal === null && (error instanceof ApiError || isLost(error));
		if (!lost && !unclear.includes(refusal ?? "")) throw error;
		const month = await read().catch(() => {
			throw error;
		});
		const outcome = judge(month, refusal);
		if (outcome === null) throw error;
		return outcome;
	}
}

const isLost = (error: unknown) =>
	error instanceof TypeError || error instanceof DOMException;

/**
 * "changed" when something was recorded meanwhile, so that it is still open.
 * "already" when an earlier press or somebody else closed it: nothing tells
 * with which signers.
 */
export const closed = (attempt: Attempt) =>
	settle(attempt, ["month_changed", "month_sent"], ({ line }, refusal) => {
		if (line.state !== "open") return "already";
		return refusal === "month_changed" ? "changed" : null;
	});

export const reopened = (attempt: Attempt) =>
	settle(attempt, ["month_not_closed"], ({ line }) =>
		line.state === "open" ? "done" : null,
	);

const trimmed = (note: string | null | undefined) => note?.trim() ?? "";

/** "already" when it was sent with another date or note, so by somebody else. */
export const sent = (attempt: Attempt, input: SendInput) =>
	settle(attempt, ["month_sent"], ({ line, sent_note }) => {
		if (line.state !== "sent") return null;
		return line.sent_on === input.sent_on &&
			trimmed(sent_note) === trimmed(input.note)
			? "done"
			: "already";
	});
