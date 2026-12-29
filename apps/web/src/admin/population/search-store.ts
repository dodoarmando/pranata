import { useSyncExternalStore } from "react";
import { onForget } from "@/admin/population/forget";
import type {
	ChangeFilter,
	FamilyFilter,
	ResidentFilter,
	StayFilter,
} from "@/api/generated/model";

// What was searched for in Penduduk, Keluarga, Peristiwa and Penduduk sementara.
// It lives in variables of this module, so that going back finds the same
// results, and it is gone after a reload: a name may stand neither in an address
// nor in the browser's storage (D-70).

const TYPING_DELAY_MS = 300;

/** A choice that is taken back is `undefined`. */
type Choices<Filter> = Partial<Omit<Filter, "text">>;

export interface Search<Filter> {
	/** As it stands in the search box. */
	text: string;
	filter: Choices<Filter>;
	/** What the list shows: the text as of the last pause in the typing. */
	asked: { filter: Choices<Filter> & { text?: string }; page: number };
}

export interface SearchStore<Filter> {
	current: () => Search<Filter>;
	subscribe: (listener: () => void) => () => void;
	/** Looks for it once the typing pauses. */
	type: (text: string) => void;
	/** Looks at once, or like `type` for a choice that is `typed`. */
	choose: (choices: Choices<Filter>, typed?: boolean) => void;
	/** Starts over with these choices and no text. */
	only: (choices: Choices<Filter>) => void;
	/** Takes every choice back; the text stays. */
	clear: () => void;
	goTo: (page: number) => void;
}

function searchStore<Filter>(): SearchStore<Filter> {
	const empty: Search<Filter> = {
		text: "",
		filter: {},
		asked: { filter: {}, page: 1 },
	};
	const listeners = new Set<() => void>();
	let state = empty;
	let timer: ReturnType<typeof setTimeout> | undefined;

	function set(change: Partial<Search<Filter>>): void {
		state = { ...state, ...change };
		for (const listener of listeners) listener();
	}

	function ask(): void {
		clearTimeout(timer);
		const text = state.text.trim();
		const filter = { ...state.filter, ...(text && { text }) };
		if (JSON.stringify(filter) === JSON.stringify(state.asked.filter)) return;
		set({ asked: { filter, page: 1 } });
	}

	function askLater(): void {
		clearTimeout(timer);
		timer = setTimeout(ask, TYPING_DELAY_MS);
	}

	onForget(() => {
		clearTimeout(timer);
		set(empty);
	});

	return {
		current: () => state,
		subscribe: (listener) => {
			listeners.add(listener);
			return () => listeners.delete(listener);
		},
		type: (text) => {
			set({ text });
			askLater();
		},
		choose: (choices, typed = false) => {
			const all = { ...state.filter, ...choices };
			set({
				filter: Object.fromEntries(
					Object.entries(all).filter(([, value]) => value !== undefined),
				) as Choices<Filter>,
			});
			if (typed) askLater();
			else ask();
		},
		only: (filter) => {
			set({ text: "", filter });
			ask();
		},
		clear: () => {
			set({ filter: {} });
			ask();
		},
		goTo: (page) => set({ asked: { ...state.asked, page } }),
	};
}

export const peopleSearch = searchStore<ResidentFilter>();
export const familySearch = searchStore<FamilyFilter>();
export const changeSearch = searchStore<ChangeFilter>();
export const staySearch = searchStore<StayFilter>();

export function useSearch<Filter>(store: SearchStore<Filter>): Search<Filter> {
	return useSyncExternalStore(store.subscribe, store.current);
}

/** How many filters are on. "Umur" is one, with a start and an end. */
export function filterCount(filter: object): number {
	const names = Object.keys(filter).map((name) =>
		name.startsWith("age_") ? "age" : name,
	);
	return new Set(names).size;
}
