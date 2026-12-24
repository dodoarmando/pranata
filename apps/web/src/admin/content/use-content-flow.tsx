import { useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";
import { useContentActions } from "@/admin/content/content-actions";
import { summaryOf, withSummary } from "@/admin/content/summary";
import type { ContentKind, ContentSummary } from "@/api/generated/model";

type Item = Parameters<typeof summaryOf>[1];

// What every workflow editor does around `useContentEditor`: a new item hands
// over to the saved item's own screen, "Ajukan" and "Terbitkan" on a new item
// create it and move it in one step, and a move or a new address of a saved
// item goes back into the editor's cached item.
//
//  - `queryKey(id)` is the item's detail query;
//  - `open(item, savedAt)` moves a new item's screen to the saved item's.
export function useContentFlow<T extends Item>(opts: {
	kind: ContentKind;
	item: T | null;
	queryKey: (id: string) => readonly unknown[];
	open: (saved: T, savedAt: string | null) => void;
	// Instead of `open` once a new item was submitted or published: a dialog
	// has nothing left to do then.
	onMoved?: () => void;
}) {
	const { kind, item, queryKey, open } = opts;
	const queryClient = useQueryClient();
	const actions = useContentActions({});
	const created = useRef<{ item: T; savedAt: string | null } | null>(null);
	const moving = useRef(false);

	function openCreated() {
		if (created.current) open(created.current.item, created.current.savedAt);
	}

	return {
		actions,
		// Pass as the editor's `onSaved`.
		onSaved(saved: T, savedAt: string | null) {
			queryClient.setQueryData(queryKey(saved.id), saved);
			if (!item) {
				created.current = { item: saved, savedAt };
				if (!moving.current) openCreated();
			}
		},
		// Creates the item through `save`, moves it, then opens it.
		async createAndMove(
			move: "submit" | "publish",
			save: () => Promise<unknown>,
		) {
			moving.current = true;
			try {
				await save();
			} finally {
				moving.current = false;
			}
			const made = created.current;
			if (!made) return;
			const moved = await actions.transition(
				move,
				summaryOf(kind, made.item, made.item.updated_at),
				made.item.updated_at,
				true,
			);
			if (moved && opts.onMoved) opts.onMoved();
			else openCreated();
		},
		// Takes the item the server answers with after a change of its own
		// (an Event's cancellation).
		replace(next: T, adoptToken: (token: string) => void) {
			adoptToken(next.updated_at);
			queryClient.setQueryData(queryKey(next.id), next);
		},
		// Pass as the publication bar's `onChanged`.
		changed(summary: ContentSummary, adoptToken: (token: string) => void) {
			if (!item) return;
			adoptToken(summary.updated_at);
			queryClient.setQueryData(queryKey(item.id), withSummary(item, summary));
		},
	};
}
