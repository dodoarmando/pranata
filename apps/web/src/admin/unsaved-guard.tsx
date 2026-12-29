import { useBlocker } from "@tanstack/react-router";
import {
	type ReactNode,
	useEffect,
	useState,
	useSyncExternalStore,
} from "react";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";

// The form on screen, asked before something inside the same screen replaces
// it: another year, tab or item. A screen has at most one guarded form.
let askFirst: ((go: () => void) => void) | null = null;

/**
 * Runs `go` at once, or after the User agreed to lose what they typed in the
 * guarded form on screen.
 */
export function leaveForm(go: () => void): void {
	if (askFirst) askFirst(go);
	else go();
}

// The forms on screen that hold something unsaved.
const unsaved = new Set<object>();
const listeners = new Set<() => void>();

function tell(): void {
	for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
	listeners.add(listener);
	return () => listeners.delete(listener);
}

/**
 * Whether a form on screen holds unsaved input. A redirect does not ask before
 * it leaves, so nothing may cause one until this is false.
 */
export function useHasUnsaved(): boolean {
	return useSyncExternalStore(
		subscribe,
		() => unsaved.size > 0,
		() => false,
	);
}

/** Says that a form holds unsaved input, for `useHasUnsaved`. */
export function useHoldsUnsaved(holds: boolean): void {
	useEffect(() => {
		if (!holds) return;
		const form = {};
		unsaved.add(form);
		tell();
		return () => {
			unsaved.delete(form);
			tell();
		};
	}, [holds]);
}

/**
 * Asks before unsaved changes are lost: to another screen, to a reload, and
 * through `leaveForm`. `version` is the token of what the server holds: once
 * it moves on, after a save or a fresh load, what stands in the form counts
 * as saved. Render the result inside the screen.
 */
export function useUnsavedGuard(
	fields: unknown,
	version: string | null,
): ReactNode {
	const now = JSON.stringify(fields);
	const [base, setBase] = useState({ version, fields: now });
	if (base.version !== version) setBase({ version, fields: now });
	const dirty = base.version === version && base.fields !== now;
	useHoldsUnsaved(dirty);
	// The same form may go on with other values: they are the new start.
	return useLeaveQuestion(dirty, () => setBase({ version, fields: now }));
}

/**
 * The question itself, while `asks`. For input that outlives its screen, and
 * is lost only in some cases. Render the result inside the screen.
 */
export function useLeaveQuestion(
	asks: boolean,
	onLeave?: () => void,
): ReactNode {
	const [next, setNext] = useState<{ go: () => void } | null>(null);

	const blocker = useBlocker({
		// Sign-in comes up when the session ends; nothing can be saved then.
		shouldBlockFn: ({ current, next: to }) =>
			asks && to.pathname !== "/masuk" && current.pathname !== to.pathname,
		enableBeforeUnload: () => asks,
		withResolver: true,
	});

	useEffect(() => {
		if (!asks) return;
		const ask = (go: () => void) => setNext({ go });
		askFirst = ask;
		return () => {
			if (askFirst === ask) askFirst = null;
		};
	}, [asks]);

	const open = blocker.status === "blocked" || next !== null;

	function stay() {
		setNext(null);
		blocker.reset?.();
	}

	function leave() {
		const { proceed } = blocker;
		onLeave?.();
		setNext(null);
		next?.go();
		proceed?.();
	}

	return (
		<Dialog open={open} onOpenChange={(value) => !value && stay()}>
			<DialogContent showCloseButton={false}>
				<DialogHeader>
					<DialogTitle>Perubahan belum disimpan</DialogTitle>
					<DialogDescription>
						Isian yang baru Anda ubah hilang bila halaman ini ditinggalkan.
					</DialogDescription>
				</DialogHeader>
				<DialogFooter>
					<Button type="button" variant="outline" onClick={leave}>
						Tinggalkan
					</Button>
					<Button type="button" onClick={stay}>
						Tetap di sini
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
