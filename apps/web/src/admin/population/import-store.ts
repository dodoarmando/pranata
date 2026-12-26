import { useSyncExternalStore } from "react";
import {
	draftFromImport,
	type FormDraft,
} from "@/admin/population/family-draft";
import { onForget } from "@/admin/population/forget";
import type {
	ImportChoice,
	ImportLine,
	ImportReport,
	RefusedFamily,
	UnknownWord,
} from "@/api/generated/model";

// The file that is being taken over and how far it is. It lives in a variable
// of this module, so it is there when the User comes back from typing a
// refused Family, and gone after a reload: nothing of it may reach the
// browser's storage (D-70).

/** A word the file spells its own way, and what the User says it means. */
export interface Word extends UnknownWord {
	// Also its field's id, so without spaces.
	key: string;
	// A value of its list; "" while nobody has said.
	value: string;
}

export interface ImportFailure {
	text: string;
	// The same file may go through the next time.
	again: boolean;
}

export interface ImportState {
	file: File | null;
	// Every word that is or was unknown in this file, so that a choice can be
	// seen and changed after the file was checked with it.
	words: readonly Word[];
	// The choices the report was made with, as they were sent.
	sent: string;
	report: ImportReport | null;
	// What was taken over from this file. Its notes come only once: a later
	// check says nothing about Families that are recorded.
	taken: { families: number; notes: readonly ImportLine[] } | null;
	// The refused Families that were saved from the family form, by their first
	// row in the file.
	saved: ReadonlySet<number>;
	// The one that was opened last, to go on from there.
	opened: number | null;
	// How many entries of a long list are shown, by the list's name.
	shown: Readonly<Record<string, number>>;
	pending: "check" | "take" | null;
	failure: ImportFailure | null;
}

const EMPTY: ImportState = {
	file: null,
	words: [],
	sent: "[]",
	report: null,
	taken: null,
	saved: new Set(),
	opened: null,
	shown: {},
	pending: null,
	failure: null,
};

let state = EMPTY;
// The forms that were opened, by the Family's first row. Their ids hold for as
// long as the file does: a save may have arrived though its answer did not.
let drafts = new Map<number, { of: RefusedFamily; draft: FormDraft }>();
// An answer to a request that belongs to another file, or to a User who has
// signed out, is dropped.
let run = 0;
const listeners = new Set<() => void>();

function set(change: Partial<ImportState>): void {
	state = { ...state, ...change };
	for (const listener of listeners) listener();
}

function reset(file: File | null): void {
	run += 1;
	drafts = new Map();
	set({ ...EMPTY, file });
}

onForget(() => reset(null));

function subscribe(listener: () => void): () => void {
	listeners.add(listener);
	return () => listeners.delete(listener);
}

export function importState(): ImportState {
	return state;
}

export function useImportState(): ImportState {
	return useSyncExternalStore(subscribe, importState);
}

/** Starts over with another file. */
export function chooseFile(file: File): void {
	reset(file);
}

/** Says what a word means; "" takes it back. */
export function chooseWord(key: string, value: string): void {
	set({
		words: state.words.map((word) =>
			word.key === key ? { ...word, value } : word,
		),
	});
}

export function choicesOf({ words }: ImportState): ImportChoice[] {
	return words
		.filter(({ value }) => value)
		.map(({ list, text, value }) => ({ list, text, value }));
}

/** Whether the report does not know yet what the User has chosen. */
export function hasNewChoices(now: ImportState): boolean {
	return JSON.stringify(choicesOf(now)) !== now.sent;
}

export function leftToType({ report, saved }: ImportState): RefusedFamily[] {
	return report?.refused.filter(({ row }) => !saved.has(row)) ?? [];
}

// The file spells one word in several ways, and which of them the API names
// may change once some Families are recorded.
const keyOf = ({ list, text }: UnknownWord) =>
	`${list}-${text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "")}`;

function mergeWords(
	before: readonly Word[],
	unknown: readonly UnknownWord[],
): Word[] {
	const asked = new Map(unknown.map((word) => [keyOf(word), word]));
	// One without a choice that is not asked about any more concerns nobody.
	const kept = before.filter(({ key, value }) => value || asked.has(key));
	const known = new Set(kept.map(({ key }) => key));
	const added = [...asked].filter(([key]) => !known.has(key));
	return [
		...kept,
		...added.map(([key, word]) => ({
			...word,
			key,
			value: word.suggested ?? "",
		})),
	];
}

/**
 * Marks a request as sent. `finish` takes its report and `fail` the reason why
 * there is none, unless the file has been replaced or forgotten since. Both
 * answer whether that is not so.
 */
export function beginImport(kind: "check" | "take"): {
	finish: (report: ImportReport) => boolean;
	fail: (failure: ImportFailure) => boolean;
} {
	run += 1;
	const mine = run;
	const sent = JSON.stringify(choicesOf(state));
	set({ pending: kind, failure: null });
	return {
		finish: (report) => {
			if (mine !== run) return false;
			const taken = kind === "take" ? report.ready : 0;
			set({
				pending: null,
				sent,
				words: mergeWords(state.words, report.words),
				// As a check of the same file would say now.
				report: taken
					? {
							...report,
							ready: 0,
							already_recorded: report.already_recorded + taken,
							notes: [],
						}
					: report,
				taken:
					kind === "take"
						? {
								families: (state.taken?.families ?? 0) + taken,
								notes: [...(state.taken?.notes ?? []), ...report.notes],
							}
						: state.taken,
			});
			return true;
		},
		fail: (failure) => {
			if (mine !== run) return false;
			set({ pending: null, failure });
			return true;
		},
	};
}

/** The Family of the report whose first row is `row`. */
export function refusedFamily(row: number): RefusedFamily | null {
	return state.report?.refused.find((family) => family.row === row) ?? null;
}

/**
 * What the form of a refused Family starts with: the same ids each time it is
 * opened, and what the latest report has of it.
 */
export function openRefused(row: number): FormDraft | null {
	const family = refusedFamily(row);
	if (!family) return null;
	const before = drafts.get(row);
	if (before?.of === family) return before.draft;
	const draft = draftFromImport(family.draft);
	if (before) {
		draft.id = before.draft.id;
		// The people of a Family stand in the order of the file, but a choice can
		// make one of two repeated rows go.
		if (before.draft.members.length === draft.members.length) {
			for (const [at, member] of draft.members.entries()) {
				member.id = before.draft.members[at]?.id ?? member.id;
			}
		}
	}
	drafts.set(row, { of: family, draft });
	return draft;
}

/** Remembers where the User left the list; `null` once they are back. */
export function markOpened(row: number | null): void {
	set({ opened: row });
}

/** Takes a Family off the list: it was saved from its form. */
export function familySaved(row: number): void {
	set({ saved: new Set([...state.saved, row]) });
}

export function showMore(list: string, count: number): void {
	set({ shown: { ...state.shown, [list]: count } });
}
