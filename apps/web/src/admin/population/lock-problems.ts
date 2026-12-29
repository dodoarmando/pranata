import type { LockProblem, LockProblemKind } from "@/api/generated/model";
import { formatCount } from "@/lib/format-count";

/** Everything of one kind that is wrong with the data. */
export interface ProblemGroup {
	kind: LockProblemKind;
	/** "3 keluarga belum punya kepala keluarga" */
	title: string;
	/** Those about a place: an RT, or a Family. */
	problems: LockProblem[];
}

const people = (problems: readonly LockProblem[]) =>
	formatCount(problems.reduce((sum, { count }) => sum + count, 0));
const lines = (problems: readonly LockProblem[]) =>
	formatCount(problems.length);

// In the order staff solve them. An RT and a Family are one line each.
const TITLES: Record<
	LockProblemKind,
	(problems: readonly LockProblem[]) => string
> = {
	nobody_recorded: () => "Belum ada penduduk yang dicatat",
	rt_not_checked: (all) => `${lines(all)} RT belum ditandai sudah diperiksa`,
	no_head: (all) => `${lines(all)} keluarga belum punya kepala keluarga`,
	birth_date_missing: (all) =>
		`${people(all)} orang belum diisi tanggal lahirnya`,
	citizenship_missing: (all) =>
		`${people(all)} orang belum diisi kewarganegaraannya`,
	changed_since_check: (all) => `${lines(all)} RT berubah sejak diperiksa`,
	nik_missing: (all) => `${people(all)} orang belum diisi NIK-nya`,
};

/** The lines of the lock's check, one group per kind of problem. */
export function groupProblems(
	problems: readonly LockProblem[],
): ProblemGroup[] {
	return (Object.keys(TITLES) as LockProblemKind[]).flatMap((kind) => {
		const found = problems.filter((problem) => problem.kind === kind);
		if (found.length === 0) return [];
		return [
			{
				kind,
				title: TITLES[kind](found),
				problems: found.filter(({ place }) => place),
			},
		];
	});
}
