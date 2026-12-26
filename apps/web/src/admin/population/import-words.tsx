import { useEffect, useMemo } from "react";
import { errorMessage } from "@/admin/government/error-message";
import { PageError, PageLoading } from "@/admin/page";
import {
	chooseWord,
	hasNewChoices,
	type ImportState,
	keepOffered,
	type Word,
} from "@/admin/population/import-store";
import { useHamletTerm } from "@/admin/population/place-picker";
import type { PopulationLists, WordList } from "@/api/generated/model";
import {
	useGetPopulationLists,
	useGetPopulationProgress,
} from "@/api/generated/population/population";
import { Button } from "@/components/ui/button";
import { NativeSelect } from "@/components/ui/native-select";
import { formatCount } from "@/lib/format-count";
import { wordListLabel } from "@/lib/import-labels";

interface Option {
	value: string;
	label: string;
}

// Without these a Family has no place or no head, so it cannot be taken over.
export function isNeeded(list: WordList): boolean {
	return list === "hamlet" || list === "relationship";
}

function byList(words: readonly Word[]): [WordList, Word[]][] {
	const lists = new Map<WordList, Word[]>();
	for (const word of words) {
		lists.set(word.list, [...(lists.get(word.list) ?? []), word]);
	}
	return [...lists];
}

// The empty word stands for the Hamlet of a file that names none, in a Village
// without RWs.
function saidNowhere(term: string): string {
	const hamlet = term.toLowerCase();
	return `Berkas ini tidak menyebut ${hamlet}. Pilih ${hamlet}nya.`;
}

function hintFor(list: WordList, words: readonly Word[], term: string): string {
	if (!isNeeded(list)) {
		return "Boleh dibiarkan. Isiannya nanti kosong dan bisa dilengkapi.";
	}
	return words.every(({ text }) => !text)
		? `Keluarganya baru bisa diambil kalau ${term.toLowerCase()}nya sudah dipilih.`
		: "Keluarganya baru bisa diambil kalau kata ini sudah dicocokkan.";
}

/** Every word that the file spells its own way, with a list to choose from. */
export function ImportWords({
	now,
	onCheck,
}: Readonly<{ now: ImportState; onCheck: () => void }>) {
	const term = useHamletTerm();
	const { options, error, retry } = useOptions();
	const { pending } = now;
	const words = now.words.filter(({ hidden }) => !hidden);
	const changed = hasNewChoices(now);
	// The API may suggest a Hamlet that no Family can be recorded in.
	useEffect(() => {
		if (!options || pending) return;
		const values = options.hamlet.map(({ value }) => value);
		keepOffered("hamlet", values);
	}, [options, pending]);
	if (!options) {
		return error ? (
			<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
				<PageError>
					Daftar pilihan belum bisa dimuat. {errorMessage(error)}
				</PageError>
				<Button type="button" variant="outline" size="sm" onClick={retry}>
					Muat lagi
				</Button>
			</div>
		) : (
			<PageLoading />
		);
	}
	return (
		<div className="grid gap-5">
			{byList(words).map(([list, ofList]) => (
				<section
					key={list}
					aria-label={wordListLabel(list, term)}
					className="grid gap-2"
				>
					<div>
						<h3 className="text-sm font-semibold">
							{wordListLabel(list, term)}
						</h3>
						<p className="text-sm/relaxed text-muted-foreground">
							{hintFor(list, ofList, term)}
						</p>
					</div>
					<ul className="divide-y rounded-lg border bg-card text-sm">
						{ofList.map((word) => (
							<li
								key={word.key}
								className="grid items-center gap-x-6 gap-y-2 px-4 py-2.5 sm:grid-cols-[minmax(0,1fr)_18rem]"
							>
								<label
									htmlFor={word.key}
									className="flex flex-wrap items-baseline gap-x-3"
								>
									<span className="font-medium wrap-anywhere">
										{word.text || saidNowhere(term)}
									</span>
									{word.people === null ? null : (
										<span className="text-muted-foreground">
											{formatCount(word.people)} orang
										</span>
									)}
								</label>
								<NativeSelect
									id={word.key}
									value={word.value}
									disabled={pending !== null}
									onChange={(event) => chooseWord(word.key, event.target.value)}
								>
									<option value="">
										{isNeeded(list) ? "Belum dipilih" : "Biarkan kosong"}
									</option>
									{options[list].map(({ value, label }) => (
										<option key={value} value={value}>
											{label}
										</option>
									))}
								</NativeSelect>
							</li>
						))}
					</ul>
				</section>
			))}
			<div className="flex flex-wrap items-center gap-x-4 gap-y-2">
				<Button
					type="button"
					variant={changed ? "default" : "outline"}
					disabled={pending !== null}
					onClick={onCheck}
				>
					{pending === "check" ? "Memeriksa…" : "Periksa lagi"}
				</Button>
				{changed ? (
					<p className="text-sm text-warning">
						Pilihan Anda belum dihitung di hasil di bawah.
					</p>
				) : null}
			</div>
		</div>
	);
}

function useOptions(): {
	// `null` until both answers are there.
	options: Record<WordList, Option[]> | null;
	error: unknown;
	retry: () => void;
} {
	const listsQuery = useGetPopulationLists({
		query: { staleTime: Number.POSITIVE_INFINITY },
	});
	const progress = useGetPopulationProgress();
	const lists = listsQuery.data;
	const rts = progress.data?.rts;
	const options = useMemo(() => {
		if (!lists || !rts) return null;
		const list = (name: keyof PopulationLists): Option[] =>
			lists[name].map(({ value, label }) => ({ value: String(value), label }));
		// One without an RT in use can hold no Family.
		const hamlets = new Map(
			rts.map(({ place }) => [place.hamlet_id, place.hamlet]),
		);
		return {
			hamlet: [...hamlets].map(([value, label]) => ({ value, label })),
			relationship: list("relationship"),
			religion: list("religion"),
			education: list("education"),
			occupation: list("occupation"),
			marital_status: list("marital_status"),
			citizenship: list("citizenship"),
		};
	}, [lists, rts]);
	return {
		options,
		error: listsQuery.error ?? progress.error,
		retry: () => {
			if (!lists) void listsQuery.refetch();
			if (!rts) void progress.refetch();
		},
	};
}
