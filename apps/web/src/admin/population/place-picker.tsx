import type { ComponentProps } from "react";
import { useVillage } from "@/admin/village-mark";
import type { Place, RtProgress } from "@/api/generated/model";
import { useGetPopulationProgress } from "@/api/generated/population/population";
import { NativeSelect } from "@/components/ui/native-select";
import { hamletLabel, rtLabel } from "@/lib/region-labels";

const FALLBACK_TERM = "Dusun";

/** What the Village calls its Hamlets. */
export function useHamletTerm(): string {
	return useVillage()?.settings.hamlet_term ?? FALLBACK_TERM;
}

/** Splits rows that come Hamlet by Hamlet into one list per Hamlet. */
export function byHamlet<Row extends { place: Place }>(
	rows: readonly Row[],
): { id: string; name: string; rows: Row[] }[] {
	const hamlets: { id: string; name: string; rows: Row[] }[] = [];
	for (const row of rows) {
		const { hamlet_id: id, hamlet: name } = row.place;
		const last = hamlets.at(-1);
		if (last?.id === id) last.rows.push(row);
		else hamlets.push({ id, name, rows: [row] });
	}
	return hamlets;
}

/** The counts of one RT, from those of the whole Village. */
export function useRt(rtId: string): {
	rt: RtProgress | undefined;
	query: ReturnType<typeof useGetPopulationProgress>;
} {
	const query = useGetPopulationProgress();
	return {
		rt: query.data?.rts.find(({ place }) => place.rt_id === rtId),
		query,
	};
}

/**
 * Chooses one of the Village's active RTs. `value` is its id, and `current` the
 * RT it stood for at first, which is offered while the others are on their way.
 * `placeholder` stands for "", when nobody has chosen yet.
 */
export function PlacePicker({
	value,
	current,
	placeholder,
	onChange,
	...props
}: Readonly<{
	value: string;
	current?: Place;
	placeholder?: string;
	onChange: (rtId: string) => void;
}> &
	Omit<
		ComponentProps<typeof NativeSelect>,
		"value" | "onChange" | "placeholder"
	>) {
	const progress = useGetPopulationProgress();
	const term = useHamletTerm();
	const rts = progress.data?.rts ?? [];
	const missing =
		current && !rts.some(({ place }) => place.rt_id === current.rt_id);
	return (
		<NativeSelect
			value={value}
			onChange={(event) => onChange(event.target.value)}
			{...props}
		>
			{placeholder ? <option value="">{placeholder}</option> : null}
			{missing ? (
				<option value={current.rt_id}>{rtLabel(current, term)}</option>
			) : null}
			{byHamlet(rts).map((hamlet) => (
				<optgroup key={hamlet.id} label={hamletLabel(term, hamlet.name)}>
					{hamlet.rows.map(({ place }) => (
						<option key={place.rt_id} value={place.rt_id}>
							{rtLabel(place, term)}
						</option>
					))}
				</optgroup>
			))}
		</NativeSelect>
	);
}

/** "RT 003 RW 001", as the title of the RT's own screen. */
export function RtName({ rtId }: Readonly<{ rtId: string }>): string {
	const { rt } = useRt(rtId);
	const term = useHamletTerm();
	return rt ? rtLabel(rt.place, term) : "RT";
}

/** "Dusun Mawar · 41 KK, 160 jiwa" */
export function RtSummary({ rtId }: Readonly<{ rtId: string }>): string | null {
	const { rt } = useRt(rtId);
	const term = useHamletTerm();
	if (!rt) return null;
	return `${hamletLabel(term, rt.place.hamlet)} · ${rt.families} KK, ${rt.residents} jiwa`;
}

/** Where the next Family goes, and how many are there already. */
export function RtTyped({ rtId }: Readonly<{ rtId: string }>) {
	const { rt } = useRt(rtId);
	const term = useHamletTerm();
	if (!rt) return null;
	const { place } = rt;
	return (
		<>
			{place.rw ? `${hamletLabel(term, place.hamlet)}, ` : null}
			{rtLabel(place, term)} · <strong>{rt.families} KK terisi</strong>
		</>
	);
}
