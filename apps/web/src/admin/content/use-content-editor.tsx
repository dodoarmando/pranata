import { useLocation, useRouteContext } from "@tanstack/react-router";
import {
	type ReactNode,
	useCallback,
	useEffect,
	useMemo,
	useRef,
	useState,
} from "react";
import { toast } from "sonner";
import { useStaleWrite } from "@/admin/stale-write";
import { ApiError, errorCode } from "@/api/fetcher";
import { DraftBanner } from "@/lib/draft-banner";
import { messageFor } from "@/lib/errors";
import { useLocalDraft } from "@/lib/local-draft";

// The toast of a save. "Terbitkan" on a new item saves and then moves it, and
// says how that ended in the same toast.
export const SAVE_TOAST = "content-save";

// A new item's editor moves to the saved item's screen with this history
// state, so that screen can say when the draft was saved.
export function savedAtState(savedAt: string | null): Record<string, unknown> {
	return { savedAt };
}

// The wiring every content editor shares: the fields as a local draft, the
// stale-write dialog, Ctrl/Cmd+S, the field errors of a refused save, and the
// token of the version being edited. The editor keeps its own field state and
// says how to read it (`fields`), put it back (`apply`) and write it (`write`).
//
//  - `item` is what the server holds, or null for a new item;
//  - `fieldsOf(item)` is the item's fields in the shape of `fields`;
//  - `apply(fields)` puts fields into the form (it should remount rich text);
//  - `write(fields, token)` creates (item null) or updates the item;
//  - `fetchLatest()` reads the live item; `onSaved(item, savedAt)` takes what
//    the server holds after a write or after "Muat versi terbaru" (`savedAt`
//    is null for the latter).
export function useContentEditor<F, T extends { updated_at: string }>(opts: {
	draftKey: string;
	item: T | null;
	fields: F;
	fieldsOf: (item: T) => F;
	apply: (fields: F) => void;
	write: (fields: F, token: string) => Promise<T>;
	fetchLatest: () => Promise<T>;
	onSaved: (item: T, savedAt: string | null) => void;
}): {
	// The `updated_at` to send with the next change; opaque.
	token: string;
	// Takes a token the server moved to by itself (a publish, a new address).
	adoptToken: (token: string) => void;
	dirty: boolean;
	pending: boolean;
	// ISO time of the last successful save from this screen.
	savedAt: string | null;
	// Field name → Indonesian copy, from the last refused save.
	fieldErrors: Record<string, string>;
	// Saves; resolves to the new token and rejects when the save was refused
	// (already reported to the User).
	save: () => Promise<string>;
	// Render both above the form.
	banner: ReactNode;
	dialog: ReactNode;
	// Drops the message under a field once the User has put it right.
	clearError: (field: string) => void;
} {
	const {
		draftKey,
		item,
		fields,
		fieldsOf,
		apply,
		write,
		fetchLatest,
		onSaved,
	} = opts;
	const { session } = useRouteContext({ from: "/admin" });
	const [token, setToken] = useState(item?.updated_at ?? "");
	// What the server holds, to tell whether there is anything unsaved.
	const [saved, setSaved] = useState(() =>
		JSON.stringify(item ? fieldsOf(item) : fields),
	);
	const submitted = useRef(saved);
	const [pending, setPending] = useState(false);
	const location = useLocation();
	const [savedAt, setSavedAt] = useState<string | null>(
		(location.state as { savedAt?: string | null }).savedAt ?? null,
	);
	const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
	const dirty = useMemo(
		() => JSON.stringify(fields) !== saved,
		[fields, saved],
	);
	const draft = useLocalDraft(draftKey, fields, token, dirty, session.user.id);

	const send = useCallback(
		async (sendToken: string): Promise<T> => {
			submitted.current = JSON.stringify(fields);
			setPending(true);
			try {
				const result = await write(fields, sendToken);
				setSaved(submitted.current);
				setToken(result.updated_at);
				const at = new Date().toISOString();
				setSavedAt(at);
				setFieldErrors({});
				draft.discard();
				onSaved(result, at);
				// One toast per press: what a move right after says replaces this.
				toast.success("Tersimpan.", { id: SAVE_TOAST });
				return result;
			} catch (error) {
				// The stale-write dialog asks what to do; no toast on top of it.
				if (errorCode(error) !== "stale_write") {
					const next: Record<string, string> = {};
					if (error instanceof ApiError) {
						for (const problem of error.problem?.errors ?? []) {
							next[problem.field] ??= messageFor(problem.code);
						}
					}
					setFieldErrors(next);
					toast.error(messageFor(errorCode(error) ?? "internal_error"));
				}
				throw error;
			} finally {
				setPending(false);
			}
		},
		[fields, write, onSaved, draft.discard],
	);

	// Replaces the local edits with what is live now.
	function adopt(latest: T) {
		const latestFields = fieldsOf(latest);
		apply(latestFields);
		setToken(latest.updated_at);
		setSaved(JSON.stringify(latestFields));
		setFieldErrors({});
		onSaved(latest, null);
		toast.success("Data terbaru dimuat.");
	}

	const stale = useStaleWrite({
		refetch: fetchLatest,
		resend: send,
		discard: adopt,
	});

	const save = useCallback(async (): Promise<string> => {
		try {
			return (await send(token)).updated_at;
		} catch (error) {
			stale.onError(error);
			throw error;
		}
	}, [send, token, stale.onError]);

	// Ctrl/Cmd+S saves, like most editors.
	useEffect(() => {
		const onKey = (event: KeyboardEvent) => {
			if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
				event.preventDefault();
				if (!pending) save().catch(() => undefined);
			}
		};
		window.addEventListener("keydown", onKey);
		return () => window.removeEventListener("keydown", onKey);
	}, [save, pending]);

	function restoreDraft() {
		const restored = draft.restore();
		// Send the draft's own token: a save someone else made after it was
		// written is then refused as stale instead of overwritten.
		setToken(restored.baseToken);
		apply(restored.value);
		setFieldErrors({});
	}

	return {
		token,
		adoptToken: setToken,
		dirty,
		pending,
		savedAt,
		fieldErrors,
		save,
		banner: (
			<DraftBanner
				pending={draft.pending}
				onRestore={restoreDraft}
				onDiscard={draft.discard}
			/>
		),
		dialog: stale.dialog,
		clearError: (field) =>
			setFieldErrors(({ [field]: _, ...others }) => others),
	};
}
