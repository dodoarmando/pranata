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
import { refreshPopulation } from "@/admin/population/forget";
import { useStaleWrite } from "@/admin/stale-write";
import { ApiError, errorCode } from "@/api/fetcher";

// A line that is up but carries nothing would otherwise keep "Menyimpan…" on
// screen for minutes.
const TIMEOUT_MS = 30_000;

/** What a draft and what is sent of it have in common. */
interface Tokened {
	id: string;
	/** `null` until it is saved for the first time. */
	updated_at?: string | null;
}

interface Request {
	signal: AbortSignal;
}

/**
 * Saves the draft of a form, and settles a `stale_write`: by itself when it is
 * the echo of a save of this form whose answer was lost, with the usual dialog
 * when somebody else saved first.
 */
export function useDraftSave<Draft extends Tokened, Input extends Tokened>({
	draft,
	setDraft,
	inputOf,
	draftOf,
	same,
	send: sendInput,
	readStored,
	done,
	onSaved,
	onRefused,
	onLoaded,
}: Readonly<{
	draft: Draft;
	setDraft: Dispatch<SetStateAction<Draft>>;
	inputOf: (draft: Draft) => Input;
	draftOf: (stored: Input) => Draft;
	// Whether what is stored is what was sent.
	same: (stored: Input, sent: Input) => boolean;
	send: (input: Input, request: Request) => Promise<unknown>;
	readStored: (id: string, request: Request) => Promise<Input>;
	// What the User is told afterwards.
	done: string;
	// Not called once the User has left the form: another may be open by then.
	onSaved: (saved: Draft) => void;
	// Any other error than a `stale_write`. The form can take the focus again.
	onRefused: (error: unknown) => void;
	// "Muat versi terbaru": the draft now holds what the API does.
	onLoaded: () => void;
}>): {
	save: (draft: Draft) => void;
	pending: boolean;
	dialog: ReactNode;
	// Why the form is not saved, when a field alone does not say it.
	failure: string | null;
	setFailure: (failure: string | null) => void;
} {
	const client = useQueryClient();
	const [pending, setPending] = useState(false);
	const [failure, setFailure] = useState<string | null>(null);
	// What was sent and may have arrived, though no answer came back.
	const attempts = useRef<Input[]>([]);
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
		mutationFn: (input: Input) =>
			sendInput(input, { signal: AbortSignal.timeout(TIMEOUT_MS) }),
		networkMode: "always",
		gcTime: 0,
	});
	const reveal = useMutation({
		mutationFn: (id: string) =>
			readStored(id, { signal: AbortSignal.timeout(TIMEOUT_MS) }),
		networkMode: "always",
		gcTime: 0,
	});

	async function readLatest(): Promise<Input & { updated_at: string }> {
		const stored = await reveal.mutateAsync(draft.id);
		return { ...stored, updated_at: stored.updated_at ?? "" };
	}

	// `next` as an edit of what is stored under `token`. The form goes on with
	// it, whatever becomes of the save.
	function rebase(next: Draft, token: string): Draft {
		const edit = { ...next, updated_at: token };
		setDraft(edit);
		return edit;
	}

	// When the API already holds `next`, it counts as saved. When it holds what
	// an earlier attempt sent, `next` goes on as an edit of that.
	async function store(next: Draft): Promise<void> {
		const input = inputOf(next);
		try {
			await send.mutateAsync(input);
		} catch (error) {
			if (!(error instanceof ApiError) || error.status >= 500) {
				attempts.current.push(input);
			}
			if (errorCode(error) !== "stale_write") throw error;
			const stored = await readLatest();
			if (same(stored, input)) return;
			if (!attempts.current.some((sent) => same(stored, sent))) {
				throw error;
			}
			// Used up, so a second refusal is somebody else's doing.
			attempts.current = [];
			await store(rebase(next, stored.updated_at));
		}
	}

	async function run(next: Draft): Promise<void> {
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
		// The form stays held until what follows has taken its place.
		toast.success(done);
		refreshPopulation(client);
		if (mounted.current) onSaved(next);
	}

	const stale = useStaleWrite({
		refetch: readLatest,
		resend: (token) => run(rebase(draft, token)),
		discard: (stored) => {
			attempts.current = [];
			setDraft(draftOf(stored));
			setFailure(null);
			onLoaded();
		},
	});

	return {
		save: (next) => {
			if (!pending) run(next).catch(stale.onError);
		},
		pending,
		dialog: stale.dialog,
		failure,
		setFailure,
	};
}
