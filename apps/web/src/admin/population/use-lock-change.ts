import {
	type UseMutationResult,
	useIsMutating,
	useMutation,
	useQueryClient,
} from "@tanstack/react-query";
import { useRouter } from "@tanstack/react-router";
import { toast } from "sonner";
import { refreshPopulation } from "@/admin/population/forget";
import { useSudo } from "@/admin/sudo";
import { errorCode } from "@/api/fetcher";

/** How long an answer about the lock may take. */
export const LOCK_TIMEOUT_MS = 30_000;
const KEY = ["lock-change"];

/** A lock or its undo is on its way, so its dialog must not close. */
export function useLockChanging(): boolean {
	return useIsMutating({ mutationKey: KEY }) > 0;
}

/**
 * Locks the data or undoes that (D-78). The session knows which of the two it
 * is, so it is read again: the menu then changes, and the guard of the open
 * screen leads to the one that takes its place.
 */
export function useLockChange<Input = void>({
	send,
	settled,
	done,
	otherwise,
}: Readonly<{
	send: (input: Input, options: { signal: AbortSignal }) => Promise<void>;
	/** The refusal that says it is so already, also when an answer was lost. */
	settled: string;
	/** What the User is told afterwards. */
	done: string;
	/** Looks at what `settled` stands for: null if it is what was sent. */
	otherwise?: (input: Input, refusal: unknown) => Promise<string | null>;
}>): UseMutationResult<string | null, unknown, Input> {
	const client = useQueryClient();
	const router = useRouter();
	const sudo = useSudo();
	return useMutation({
		mutationKey: KEY,
		mutationFn: async (input: Input) => {
			try {
				await sudo(() =>
					send(input, { signal: AbortSignal.timeout(LOCK_TIMEOUT_MS) }),
				);
			} catch (error) {
				if (errorCode(error) !== settled) throw error;
				return (await otherwise?.(input, error)) ?? null;
			}
			return null;
		},
		// Offline it fails at once, instead of waiting without a word.
		networkMode: "always",
		gcTime: 0,
		onSuccess: async (news) => {
			await router.invalidate();
			if (news) toast.warning(news);
			else toast.success(done);
		},
		// A refusal means that something changed since the screen was read.
		onSettled: () => refreshPopulation(client),
	});
}
