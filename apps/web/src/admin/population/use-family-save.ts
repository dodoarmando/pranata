import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
	type Dispatch,
	type ReactNode,
	type SetStateAction,
	useEffect,
	useRef,
	useState,
} from "react";
import { flushSync } from "react-dom";
import { toast } from "sonner";
import {
	type Attempt,
	draftFromInput,
	type FormDraft,
	inputFromDraft,
	sameFamily,
	settleIds,
} from "@/admin/population/family-draft";
import { refreshPopulation } from "@/admin/population/forget";
import { useStaleWrite } from "@/admin/stale-write";
import { ApiError, errorCode } from "@/api/fetcher";
import type { FamilyInput } from "@/api/generated/model";
import {
	createFamily,
	revealFamily,
	updateFamily,
} from "@/api/generated/population/population";

// A line that is up but carries nothing would otherwise keep "Menyimpan…" on
// screen for minutes.
const TIMEOUT_MS = 30_000;

export interface SavedFamily {
	id: string;
	rt_id: string;
}

/**
 * Saves the Family of a form, and settles a `stale_write`: by itself when it is
 * the echo of a save of this form whose answer was lost, with the usual dialog
 * when somebody else saved first.
 */
export function useFamilySave({
	draft,
	setDraft,
	onSaved,
	onRefused,
	onLoaded,
}: Readonly<{
	draft: FormDraft;
	setDraft: Dispatch<SetStateAction<FormDraft>>;
	// Not called once the User has left the form: another may be open by then.
	onSaved: (saved: SavedFamily) => void;
	// Any other error than a `stale_write`. The form can take the focus again.
	onRefused: (error: unknown) => void;
	// "Muat versi terbaru": the draft now holds what the API does.
	onLoaded: () => void;
}>): {
	save: () => void;
	pending: boolean;
	dialog: ReactNode;
	// Why the form is not saved, when a field alone does not say it.
	failure: string | null;
	setFailure: (failure: string | null) => void;
} {
	const client = useQueryClient();
	const [pending, setPending] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);
	const attempts = useRef<Attempt[]>([]);
	const latest = useRef<FamilyInput | null>(null);
	const mounted = useRef(true);
	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
		};
	}, []);

	// Offline both fail at once and say so. By default they would wait, and a
	// save would be sent later behind the User's back.
	const send = useMutation({
		mutationFn: (input: FamilyInput) => {
			const signal = AbortSignal.timeout(TIMEOUT_MS);
			return input.updated_at
				? updateFamily(input.id, input, { signal })
				: createFamily(input, { signal });
		},
		networkMode: "always",
		gcTime: 0,
	});
	const reveal = useMutation({
		mutationFn: (id: string) =>
			revealFamily(id, { signal: AbortSignal.timeout(TIMEOUT_MS) }),
		networkMode: "always",
		gcTime: 0,
	});

	async function readLatest(): Promise<FamilyInput & { updated_at: string }> {
		const stored = await reveal.mutateAsync(draft.id);
		latest.current = stored;
		return { ...stored, updated_at: stored.updated_at ?? "" };
	}

	// `draft` as an edit of what was read last, with the ids its people have
	// there. The form goes on with it, whatever becomes of the save.
	function rebase(next: FormDraft, token: string) {
		const edit = {
			...next,
			updated_at: token,
			members: settleIds(
				next.members,
				attempts.current,
				latest.current?.members ?? [],
			),
		};
		setDraft(edit);
		return edit;
	}

	// When the API already holds `next`, it counts as saved. When it holds what
	// an earlier attempt sent, `next` goes on as an edit of that.
	async function store(next: FormDraft): Promise<void> {
		const { input } = inputFromDraft(next);
		try {
			await send.mutateAsync(input);
		} catch (error) {
			if (!(error instanceof ApiError) || error.status >= 500) {
				const keys = next.members.map((member) => member.key);
				attempts.current.push({ keys, input });
			}
			if (errorCode(error) !== "stale_write") throw error;
			const stored = await readLatest();
			if (sameFamily(stored, input)) return;
			if (!attempts.current.some((sent) => sameFamily(stored, sent.input))) {
				throw error;
			}
			const edit = rebase(next, stored.updated_at);
			// Used up, so a second refusal is somebody else's doing.
			attempts.current = [];
			await store(edit);
		}
	}

	async function run(next: FormDraft): Promise<void> {
		setPending(true);
		setFailure(null);
		try {
			await store(next);
		} catch (error) {
			// The fields take no focus while they are held.
			flushSync(() => setPending(false));
			if (errorCode(error) !== "stale_write" && mounted.current) {
				onRefused(error);
			}
			throw error;
		}
		setPending(false);
		toast.success("Keluarga tersimpan.");
		refreshPopulation(client);
		if (mounted.current) onSaved({ id: next.id, rt_id: next.rt_id });
	}

	const stale = useStaleWrite({
		refetch: readLatest,
		resend: (token) => run(rebase(draft, token)),
		discard: (stored) => {
			attempts.current = [];
			setDraft(draftFromInput(stored));
			setFailure(null);
			onLoaded();
		},
	});

	return {
		save: () => {
			if (!pending) run(draft).catch(stale.onError);
		},
		pending,
		dialog: stale.dialog,
		failure,
		setFailure,
	};
}
