import { expect, it } from "@rstest/core";
import type { LockProblem, LockProblemKind } from "@/api/generated/model";
import { groupProblems } from "./lock-problems";

const place = { rt_id: "1", rt: 1, rw: 1, hamlet_id: "2", hamlet: "Mawar" };

const ofRt = (kind: LockProblemKind, count = 2): LockProblem => ({
	kind,
	place,
	count,
});

const ofFamily = (kind: LockProblemKind, count: number): LockProblem => ({
	kind,
	place,
	family: { id: "3", head_name: "Sutrisno", place },
	count,
});

const titles = (problems: LockProblem[]) =>
	groupProblems(problems).map(({ title }) => title);

it("counts RTs and Families by their lines, and people by their number", () => {
	expect(
		titles([
			ofRt("rt_not_checked", 8),
			ofRt("rt_not_checked", 1200),
			ofFamily("no_head", 1),
			ofFamily("birth_date_missing", 2),
			ofFamily("birth_date_missing", 1300),
			ofFamily("citizenship_missing", 1),
		]),
	).toEqual([
		"2 RT belum ditandai sudah diperiksa",
		"1 keluarga belum punya kepala keluarga",
		"1.302 orang belum diisi tanggal lahirnya",
		"1 orang belum diisi kewarganegaraannya",
	]);
	// A Family can be gone since the tick, so the count may be 0.
	expect(
		titles([ofFamily("nik_missing", 3), ofRt("changed_since_check", 0)]),
	).toEqual(["1 RT berubah sejak diperiksa", "3 orang belum diisi NIK-nya"]);
});

it("says that nobody is recorded without naming a place", () => {
	expect(groupProblems([{ kind: "nobody_recorded", count: 0 }])).toEqual([
		{
			kind: "nobody_recorded",
			title: "Belum ada penduduk yang dicatat",
			problems: [],
		},
	]);
	expect(groupProblems([])).toEqual([]);
});
