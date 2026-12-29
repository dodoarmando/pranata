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
	WordList,
} from "@/api/generated/model";
import { ABOUT_THE_FILE } from "@/lib/import-labels";

// The file that is being taken over and how far it is. It lives in a variable
// of this module, so it is there when the User comes back from typing a
// refused Family, and gone after a reload: nothing of it may reach the
// browser's storage (D-70).

/** A word the file spells its own way, and what the User says it means. */
export interface Word extends Pick<UnknownWord, "list" | "text" | "names_rw"> {
	// Also its field's id, so without spaces.
	key: string;
	// How many have it; `null` when only some of them are left and nobody says
	// how many.
	people: number | null;
	// A value of its list; "" while nobody has said.
	value: string;
	// Nobody who is left has it. It is still sent: a Family without a usable
	// number is recognised as recorded only through what was chosen for it.
	hidden?: boolean;
}

export interface ImportFailure {
	text: string;
	// The same file may go through the next time.
	again: boolean;
	// A take-over that may have happened, though no answer says so.
	lost?: boolean;
}

export interface ImportState {
	file: File | null;
	// Every word that is or was unknown in this file, so that a choice can be
	// seen and changed after the file was checked with it.
	words: readonly Word[];
	// The User said what a word means, and nothing was taken over with it yet.
	chosen: boolean;
	// The choices the report was made with, by the word's key.
	sent: Readonly<Record<string, string>>;
	report: ImportReport | null;
	// What was taken over from this file. Its notes come only once: a later
	// check says nothing about Families that are recorded.
	taken: { families: number; notes: readonly ImportLine[] } | null;
	// The report before a take-over whose answer was lost, until another one
	// tells whether it happened.
	lost: ImportReport | null;
	// The refused Families that were saved from the family form, by their first
	// row in the file.
	saved: ReadonlySet<number>;
	// Those the User will not type, such as a line of totals, likewise.
	aside: ReadonlySet<number>;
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
	chosen: false,
	sent: {},
	report: null,
	taken: null,
	lost: null,
	saved: new Set(),
	aside: new Set(),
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
		chosen: true,
		words: state.words.map((word) =>
			word.key === key ? { ...word, value } : word,
		),
	});
}

/**
 * Takes back what was suggested or chosen for a list and is not on offer there,
 * such as a Hamlet without an RT in use.
 */
export function keepOffered(list: WordList, values: readonly string[]): void {
	const isGone = (word: Word) =>
		word.list === list && word.value !== "" && !values.includes(word.value);
	if (!state.words.some(isGone)) return;
	set({
		words: state.words.map((word) =>
			isGone(word) ? { ...word, value: "" } : word,
		),
	});
}

export function choicesOf({ words }: ImportState): ImportChoice[] {
	return words
		.filter(({ value }) => value)
		.map(({ list, text, value }) => ({ list, text, value }));
}

/** Whether the report does not know yet what the User has chosen. */
export function hasNewChoices({ words, sent }: ImportState): boolean {
	return words.some(({ key, value }) => value !== (sent[key] ?? ""));
}

export function leftToType({
	report,
	saved,
	aside,
}: ImportState): RefusedFamily[] {
	return (
		report?.refused.filter(({ row }) => !saved.has(row) && !aside.has(row)) ??
		[]
	);
}

/** The refused Families that the User has put aside. */
export function asideOf({
	report,
	saved,
	aside,
}: ImportState): RefusedFamily[] {
	return (
		report?.refused.filter(({ row }) => !saved.has(row) && aside.has(row)) ?? []
	);
}

// The file spells one word in several ways, and which of them the API names
// may change once some Families are recorded.
const keyOf = ({ list, text }: UnknownWord) =>
	`${list}-${text.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "")}`;

// Whether somebody who is left may have a word that was matched: the drafts
// hold what it means. A Hamlet's word shows only in the place, and there as one
// of several spellings, so it stays for as long as there is a Family.
function mayBeLeft({ list, value }: Word, { refused }: ImportReport): boolean {
	return refused.some(
		({ draft }) =>
			list === "hamlet" ||
			draft.members.some((member) => String(member[list] ?? "") === value),
	);
}

function mergeWords(
	before: readonly Word[],
	report: ImportReport,
	someTaken: boolean,
): Word[] {
	const asked = new Map(report.words.map((word) => [keyOf(word), word]));
	const kept = before.flatMap((word): Word[] => {
		const now = asked.get(word.key);
		asked.delete(word.key);
		if (now) {
			return [
				{ ...word, text: now.text, people: now.people, hidden: undefined },
			];
		}
		// Nobody asks about it any more: it is matched, or concerns nobody.
		if (!word.value) return [];
		if (!someTaken) return [word];
		return mayBeLeft(word, report)
			? [{ ...word, people: null, hidden: undefined }]
			: [{ ...word, people: null, hidden: true }];
	});
	const added = [...asked].map(([key, { suggested, ...word }]) => ({
		...word,
		key,
		value: suggested ?? "",
	}));
	return [...kept, ...added];
}

const isOfAFamily = ({ code }: ImportLine) => !ABOUT_THE_FILE.has(code);

/**
 * How many Families a take-over without an answer has recorded: those that are
 * recorded since, without the ones that were typed. It records all that were
 * ready or none, so fewer than that are somebody else's.
 */
function takenUnseen(
	lost: ImportReport,
	report: ImportReport,
	saved: ReadonlySet<number>,
): number {
	const rowsOf = ({ refused }: ImportReport) =>
		new Set(refused.map(({ row }) => row));
	const [before, now] = [rowsOf(lost), rowsOf(report)];
	const typed = lost.refused.filter(
		({ row, problems }) =>
			!now.has(row) &&
			(saved.has(row) ||
				// Once one of the two is typed, the other counts as recorded too.
				problems.some(({ code }) => code === "family_twice")),
	).length;
	// Ready before, and refused because of what was typed.
	const refusedSince = [...now].filter((row) => !before.has(row)).length;
	const count = report.already_recorded - lost.already_recorded - typed;
	return count > 0 && count >= lost.ready - refusedSince
		? Math.min(count, lost.ready)
		: 0;
}

/**
 * Marks a request as sent. `finish` takes its report and `fail` the reason why
 * there is none (`null` when it is not worth a word), unless the file has been replaced or forgotten since. Both
 * answer whether that is not so.
 */
export function beginImport(kind: "check" | "take"): {
	finish: (report: ImportReport) => boolean;
	fail: (failure: ImportFailure | null) => boolean;
} {
	run += 1;
	const mine = run;
	const sent = Object.fromEntries(
		state.words.map(({ key, value }) => [key, value]),
	);
	set({ pending: kind, failure: null });
	return {
		finish: (report) => {
			if (mine !== run) return false;
			const { lost, saved } = state;
			const unseen = lost ? takenUnseen(lost, report, saved) : 0;
			const justNow = kind === "take" ? report.ready : 0;
			const taken =
				kind === "take" || unseen > 0
					? {
							families: (state.taken?.families ?? 0) + unseen + justNow,
							notes: [
								...(state.taken?.notes ?? []),
								...(unseen > 0 && lost ? lost.notes.filter(isOfAFamily) : []),
								...(kind === "take" ? report.notes.filter(isOfAFamily) : []),
							],
						}
					: state.taken;
			const words = mergeWords(state.words, report, (taken?.families ?? 0) > 0);
			set({
				pending: null,
				sent,
				taken,
				chosen: kind === "take" ? false : state.chosen,
				// It may still be on its way as long as nothing of it is seen.
				lost: kind === "take" || unseen > 0 ? null : lost,
				// The answer of a take-over still counts who it took, so nothing
				// is said of the counts until a check.
				words: justNow
					? words.map((word) => ({ ...word, people: null }))
					: words,
				// As a check of the same file would say now.
				report: justNow
					? {
							...report,
							ready: 0,
							already_recorded: report.already_recorded + justNow,
							notes: report.notes.filter((line) => !isOfAFamily(line)),
						}
					: report,
			});
			return true;
		},
		fail: (failure) => {
			if (mine !== run) return false;
			set({
				pending: null,
				failure,
				...(failure?.lost ? { lost: state.report } : {}),
			});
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

/** Leaves a Family out of what is left to type. */
export function putAside(row: number): void {
	set({ aside: new Set([...state.aside, row]) });
}

export function takeBack(row: number): void {
	set({ aside: new Set([...state.aside].filter((one) => one !== row)) });
}

export function showMore(list: string, count: number): void {
	set({ shown: { ...state.shown, [list]: count } });
}
