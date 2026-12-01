import { useCallback, useEffect, useRef, useState } from "react";

// Keys look like `pranata:draft:{screen}:{id}`.
// `userId` is the Administrator who wrote it: on a shared office computer
// nobody is offered, or can publish, somebody else's unsaved text.
export interface LocalDraft<T> {
	value: T;
	baseToken: string;
	savedAt: string;
	userId: string;
}

const PREFIX = "pranata:draft:";

const SAVE_EVERY_MS = 1000;

// Storage can be missing or full (private windows, SSR): a draft is a
// convenience, so every failure here is silent.
function store(): Storage | null {
	try {
		return globalThis.localStorage ?? null;
	} catch {
		return null;
	}
}

export function saveLocalDraft<T>(
	key: string,
	value: T,
	baseToken: string,
	userId: string,
): void {
	try {
		const draft: LocalDraft<T> = {
			value,
			baseToken,
			savedAt: new Date().toISOString(),
			userId,
		};
		store()?.setItem(key, JSON.stringify(draft));
	} catch {
		// Quota exceeded or storage blocked.
	}
}

// A draft written by another User is discarded, not returned.
export function readLocalDraft<T>(
	key: string,
	userId: string,
): LocalDraft<T> | null {
	try {
		const raw = store()?.getItem(key);
		if (!raw) return null;
		const parsed = JSON.parse(raw) as Partial<LocalDraft<T>> | null;
		if (
			parsed === null ||
			typeof parsed !== "object" ||
			!("value" in parsed) ||
			typeof parsed.baseToken !== "string" ||
			typeof parsed.savedAt !== "string" ||
			typeof parsed.userId !== "string"
		) {
			return null;
		}
		if (parsed.userId !== userId) {
			clearLocalDraft(key);
			return null;
		}
		return parsed as LocalDraft<T>;
	} catch {
		return null;
	}
}

export function clearLocalDraft(key: string): void {
	try {
		store()?.removeItem(key);
	} catch {
		// Storage blocked.
	}
}

// On explicit sign-out: removes every draft the signed-in User left behind.
// An expiry redirect must not call this; keeping the draft is the point.
export function clearUserDrafts(userId: string): void {
	try {
		const storage = store();
		if (!storage) return;
		const keys = Array.from({ length: storage.length }, (_, i) =>
			storage.key(i),
		);
		for (const key of keys) {
			if (!key?.startsWith(PREFIX)) continue;
			const raw = storage.getItem(key);
			try {
				if (
					(JSON.parse(raw ?? "null") as LocalDraft<unknown>)?.userId === userId
				) {
					storage.removeItem(key);
				}
			} catch {
				storage.removeItem(key);
			}
		}
	} catch {
		// Storage blocked.
	}
}

// Keeps unsaved edits in this browser so an expired session or a closed tab
// does not lose them. While `dirty` it saves `value` at most once a second;
// when `dirty` turns false again (a successful save) the draft is cleared.
// A draft found on mount is offered through `pending` and is left untouched
// until the user restores or discards it.
export function useLocalDraft<T>(
	key: string,
	value: T,
	baseToken: string | null,
	dirty: boolean,
	userId: string,
): {
	pending: { value: T; baseToken: string; savedAt: string } | null;
	// The draft with the token it was written against. The screen must send
	// that token, not the current one, so a change saved by someone else in
	// the meantime is refused as a stale write instead of overwritten.
	restore: () => { value: T; baseToken: string };
	discard: () => void;
} {
	const [pending, setPending] = useState<{
		value: T;
		baseToken: string;
		savedAt: string;
	} | null>(null);
	const latest = useRef({ value, baseToken });
	latest.current = { value, baseToken };
	const lastSaved = useRef(0);
	const wasDirty = useRef(false);

	// Read after mount: the server has no storage to read.
	useEffect(() => {
		const found = readLocalDraft<T>(key, userId);
		setPending(
			found
				? {
						value: found.value,
						baseToken: found.baseToken,
						savedAt: found.savedAt,
					}
				: null,
		);
	}, [key, userId]);

	const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
	const cancel = useCallback(() => {
		if (timer.current) clearTimeout(timer.current);
		timer.current = null;
	}, []);
	useEffect(() => cancel, [cancel]);

	// A throttle, not a debounce: the first edit arms one timer and later
	// edits leave it alone, so steady typing still saves every second. `value`
	// is a dependency only so an edit after the timer fired arms a new one.
	// biome-ignore lint/correctness/useExhaustiveDependencies: see above
	useEffect(() => {
		if (!dirty) {
			cancel();
			if (wasDirty.current) {
				// Saved (or reloaded): any draft, found or kept, is out of date.
				clearLocalDraft(key);
				setPending(null);
			}
			wasDirty.current = false;
			return;
		}
		wasDirty.current = true;
		if (pending) {
			cancel();
			return;
		}
		if (timer.current || latest.current.baseToken === null) return;
		const wait = Math.max(0, lastSaved.current + SAVE_EVERY_MS - Date.now());
		timer.current = setTimeout(() => {
			timer.current = null;
			const { value: current, baseToken: token } = latest.current;
			if (token === null) return;
			saveLocalDraft(key, current, token, userId);
			lastSaved.current = Date.now();
		}, wait);
	}, [key, value, dirty, pending, cancel, userId]);

	const restore = useCallback((): { value: T; baseToken: string } => {
		const restored = pending as { value: T; baseToken: string };
		setPending(null);
		return { value: restored.value, baseToken: restored.baseToken };
	}, [pending]);

	const discard = useCallback(() => {
		clearLocalDraft(key);
		setPending(null);
	}, [key]);

	return { pending, restore, discard };
}
