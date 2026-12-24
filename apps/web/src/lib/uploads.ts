import { useEffect, useSyncExternalStore } from "react";

// How many photo uploads are on their way on this screen. A form saved before
// its photo has arrived would be stored without it, so the save buttons wait.
let running = 0;
const listeners = new Set<() => void>();

function change(by: number): void {
	running += by;
	for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
	listeners.add(listener);
	return () => {
		listeners.delete(listener);
	};
}

/** Counts this component as uploading for as long as `busy` holds. */
export function useReportUpload(busy: boolean): void {
	useEffect(() => {
		if (!busy) return;
		change(1);
		return () => change(-1);
	}, [busy]);
}

/** Whether any photo is still on its way. */
export function useUploading(): boolean {
	return useSyncExternalStore(subscribe, () => running > 0);
}
