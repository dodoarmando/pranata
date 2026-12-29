import {
	type UseMutationResult,
	useIsMutating,
	useMutation,
	useQueryClient,
} from "@tanstack/react-query";
import { refreshPopulation } from "@/admin/population/forget";
import { monthPath } from "@/admin/population/months";
import type { MonthDetail } from "@/api/generated/model";
import {
	getGetMonthQueryKey,
	getMonth,
} from "@/api/generated/population/population";

const READ_TIMEOUT_MS = 15_000;
const KEY = ["month-change"];

/** A month is being closed, reopened or sent, so its dialog must not close. */
export function useMonthChanging(): boolean {
	return useIsMutating({ mutationKey: KEY }) > 0;
}

/**
 * Closes, reopens or sends a month (D-82). It takes until the page shows the
 * month as it is afterwards, so that no button of before is left to press.
 */
export function useMonthChange<Outcome extends string, Input = void>({
	month,
	change,
	onOutcome,
}: Readonly<{
	/** Its first day. */
	month: string;
	change: (input: Input, read: () => Promise<MonthDetail>) => Promise<Outcome>;
	onOutcome: (outcome: Outcome) => void;
}>): UseMutationResult<Outcome, unknown, Input> {
	const client = useQueryClient();
	const path = monthPath(month);
	async function read(): Promise<MonthDetail> {
		const detail = await getMonth(path, {
			signal: AbortSignal.timeout(READ_TIMEOUT_MS),
		});
		client.setQueryData(getGetMonthQueryKey(path), detail);
		return detail;
	}
	return useMutation({
		mutationKey: KEY,
		mutationFn: async (input: Input) => {
			const outcome = await change(input, read);
			// It went through, whether or not the page can be read again now.
			if (outcome === "done") await read().catch(() => null);
			return outcome;
		},
		// Offline it fails at once, instead of waiting without a word.
		networkMode: "always",
		gcTime: 0,
		onSuccess: onOutcome,
		onSettled: () => refreshPopulation(client),
	});
}
