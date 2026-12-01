import { useCallback, useEffect, useRef, useState } from "react";

// Keys look like `pranata:draft:{screen}:{id}`.
export interface LocalDraft<T> {
	value: T;
	baseToken: string;
	savedAt: string;
}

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
): void {
	try {
		const draft: LocalDraft<T> = {
			value,
			baseToken,
			savedAt: new Date().toISOString(),
		};
		store()?.setItem(key, JSON.stringify(draft));
	} catch {
		// Quota exceeded or storage blocked.
	}
}

export function readLocalDraft<T>(key: string): LocalDraft<T> | null {
	try {
		const raw = store()?.getItem(key);
		if (!raw) return null;
		const parsed = JSON.parse(raw) as Partial<LocalDraft<T>> | null;
		if (
			parsed === null ||
			typeof parsed !== "object" ||
			!("value" in parsed) ||
			typeof parsed.baseToken !== "string" ||
			typeof parsed.savedAt !== "string"
		) {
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
): {
	pending: { value: T; savedAt: string } | null;
	restore: () => T;
	discard: () => void;
} {
	const [pending, setPending] = useState<{ value: T; savedAt: string } | null>(
		null,
	);
	const latest = useRef({ value, baseToken });
	latest.current = { value, baseToken };
	const lastSaved = useRef(0);
	const wasDirty = useRef(false);

	// Read after mount: the server has no storage to read.
	useEffect(() => {
		const found = readLocalDraft<T>(key);
		setPending(found ? { value: found.value, savedAt: found.savedAt } : null);
	}, [key]);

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
			saveLocalDraft(key, current, token);
			lastSaved.current = Date.now();
		}, wait);
	}, [key, value, dirty, pending, cancel]);

	const restore = useCallback((): T => {
		const restored = pending?.value as T;
		setPending(null);
		return restored;
	}, [pending]);

	const discard = useCallback(() => {
		clearLocalDraft(key);
		setPending(null);
	}, [key]);

	return { pending, restore, discard };
}
