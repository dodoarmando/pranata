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

// Nobody may confirm figures they did not see, so the month is read once more
// before it is closed or sent. It names no version of them (D-82).
const sameFigures = (a: MonthDetail, b: MonthDetail) =>
	JSON.stringify([a.rows, a.total]) === JSON.stringify([b.rows, b.total]);

/**
 * "changed" when something was recorded since `shown`, or while the month was
 * closed, so that it is still open. "already" when an earlier press or somebody
 * else closed it: nothing tells with which signers.
 */
export async function closed(attempt: Attempt, shown: MonthDetail) {
	const now = await attempt.read();
	if (now.line.state !== "open") return "already";
	if (!sameFigures(shown, now)) return "changed";
	return settle(
		attempt,
		["month_changed", "month_sent"],
		({ line }, refusal) => {
			if (line.state !== "open") return "already";
			return refusal === "month_changed" ? "changed" : null;
		},
	);
}

export const reopened = (attempt: Attempt) =>
	settle(attempt, ["month_not_closed"], ({ line }) =>
		line.state === "open" ? "done" : null,
	);

const trimmed = (note: string | null | undefined) => note?.trim() ?? "";

/**
 * "already" when it was sent with another date or note, so by somebody else.
 * "changed" when it is no longer the closed month that `shown` was: it was
 * reopened, and maybe closed again with other figures.
 */
export async function sent(
	attempt: Attempt,
	input: SendInput,
	shown: MonthDetail,
) {
	const judge = ({ line, sent_note }: MonthDetail) => {
		if (line.state !== "sent") return null;
		return line.sent_on === input.sent_on &&
			trimmed(sent_note) === trimmed(input.note)
			? "done"
			: "already";
	};
	const now = await attempt.read();
	const earlier = judge(now);
	if (earlier) return earlier;
	if (now.line.state !== "closed" || !sameFigures(shown, now)) return "changed";
	return settle(attempt, ["month_sent"], judge);
}
