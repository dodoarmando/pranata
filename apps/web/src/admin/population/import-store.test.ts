import { beforeEach, describe, expect, it } from "@rstest/core";
import type {
	ImportReport,
	RefusedFamily,
	UnknownWord,
} from "@/api/generated/model";
import { forgetPopulation } from "./forget";
import {
	asideOf,
	beginImport,
	choicesOf,
	chooseFile,
	chooseWord,
	familySaved,
	hasNewChoices,
	importState,
	keepOffered,
	leftToType,
	openRefused,
	putAside,
	takeBack,
} from "./import-store";

const FILE = new File(["x"], "prodeskel.xls");
const COUSIN: UnknownWord = {
	list: "relationship",
	text: "Sepupu Jauh",
	people: 1,
};

function refused(row: number): RefusedFamily {
	return {
		row,
		place: "RT 002 RW 001 MAWAR",
		head_name: "NURHAYATI",
		problems: [{ code: "head_missing", row, name: "NURHAYATI" }],
		draft: {
			rt_id: "3f0c7f56-6f0a-4a3f-9d0e-1f6f0d1f7a01",
			members: [{ name: "NURHAYATI" }, { name: "ILHAM" }],
		},
	};
}

function report(change: Partial<ImportReport> = {}): ImportReport {
	return {
		layout: "prodeskel",
		people: 34,
		families: 15,
		ready: 10,
		already_recorded: 0,
		words: [COUSIN],
		notes: [{ code: "nik_digits", row: 7, name: "SUMINAH" }],
		refused: [refused(18), refused(20)],
		...change,
	};
}

const finish = (kind: "check" | "take", answer: ImportReport) =>
	beginImport(kind).finish(answer);
const wordKey = (at = 0) => importState().words[at]?.key ?? "";
const idsOf = (row: number) => {
	const draft = openRefused(row);
	return [draft?.id, ...(draft?.members.map(({ id }) => id) ?? [])];
};

describe("the import store", () => {
	beforeEach(() => {
		chooseFile(FILE);
	});

	// A suggestion is no input: the next check of the file makes it again.
	it("knows what the User chose that nothing was taken over with", () => {
		finish("check", report({ words: [{ ...COUSIN, suggested: "relative" }] }));
		expect(importState().chosen).toBe(false);
		chooseWord(wordKey(), "other");
		expect(importState().chosen).toBe(true);
		finish("check", report());
		expect(importState().chosen).toBe(true);
		finish("take", report());
		expect(importState().chosen).toBe(false);
		chooseWord(wordKey(), "relative");
		chooseFile(FILE);
		expect(importState().chosen).toBe(false);
	});

	it("knows a word that stands for an RW of a file without Hamlets", () => {
		const rw: UnknownWord = {
			list: "hamlet",
			text: "RW 002",
			people: 4,
			names_rw: true,
		};
		finish("check", report({ words: [rw] }));
		expect(importState().words).toMatchObject([{ names_rw: true }]);
		chooseWord(wordKey(), "7d3c");
		expect(choicesOf(importState())).toEqual([
			{ list: "hamlet", text: "RW 002", value: "7d3c" },
		]);
		finish("check", report({ words: [] }));
		expect(importState().words).toMatchObject([{ names_rw: true }]);
	});

	it("starts each word with what is suggested for it", () => {
		const hamlet: UnknownWord = {
			list: "hamlet",
			text: "Mawer",
			people: 4,
			suggested: "7d3c",
		};
		finish("check", report({ words: [hamlet, COUSIN] }));
		expect(importState().words.map(({ value }) => value)).toEqual(["7d3c", ""]);
		expect(choicesOf(importState())).toEqual([
			{ list: "hamlet", text: "Mawer", value: "7d3c" },
		]);
		// The report was made without it.
		expect(hasNewChoices(importState())).toBe(true);
	});

	it("keeps a chosen word in sight after the file was checked with it", () => {
		finish("check", report());
		expect(hasNewChoices(importState())).toBe(false);
		chooseWord(wordKey(), "relative");
		expect(hasNewChoices(importState())).toBe(true);
		finish("check", report({ words: [], ready: 11 }));
		expect(hasNewChoices(importState())).toBe(false);
		expect(importState().words).toMatchObject([
			{ text: "Sepupu Jauh", value: "relative" },
		]);
		// Taken back, it is asked about again, and once.
		chooseWord(wordKey(), "");
		finish("check", report({ words: [{ ...COUSIN, text: "SEPUPU JAUH" }] }));
		expect(importState().words).toHaveLength(1);
		// Nobody has it any more: there is nothing to choose.
		finish("check", report({ words: [] }));
		expect(importState().words).toEqual([]);
	});

	it("goes by the choices that were sent, not by those made meanwhile", () => {
		finish("check", report());
		const check = beginImport("check");
		chooseWord(wordKey(), "relative");
		check.finish(report());
		expect(hasNewChoices(importState())).toBe(true);
	});

	it("counts what was taken over as recorded, and keeps its notes", () => {
		finish("check", report());
		finish("take", report());
		expect(importState().report).toMatchObject({
			ready: 0,
			already_recorded: 10,
			notes: [],
		});
		expect(importState().taken).toMatchObject({ families: 10 });
		finish("take", report({ ready: 1, already_recorded: 10, notes: [] }));
		const { taken } = importState();
		expect(taken?.families).toBe(11);
		expect(taken?.notes).toHaveLength(1);
	});

	it("takes a saved Family off the list, also after another check", () => {
		finish("check", report());
		expect(leftToType(importState())).toHaveLength(2);
		familySaved(18);
		expect(leftToType(importState()).map(({ row }) => row)).toEqual([20]);
		finish("check", report());
		expect(leftToType(importState()).map(({ row }) => row)).toEqual([20]);
	});

	it("counts who has a word by the latest report", () => {
		finish("check", report({ words: [{ ...COUSIN, people: 21 }] }));
		finish(
			"check",
			report({ words: [{ ...COUSIN, text: "SEPUPU JAUH", people: 5 }] }),
		);
		expect(importState().words).toMatchObject([
			{ text: "SEPUPU JAUH", people: 5 },
		]);
	});

	it("offers a chosen word after a take-over while somebody left has it", () => {
		finish("check", report({ words: [{ ...COUSIN, people: 21 }] }));
		chooseWord(wordKey(), "relative");
		const left = refused(18);
		left.draft.members[1] = { name: "ILHAM", relationship: "relative" };
		finish("check", report({ words: [], refused: [left] }));
		// Before anything is taken, everyone in the file still has it.
		expect(importState().words).toMatchObject([{ people: 21 }]);
		finish("take", report({ words: [], refused: [left] }));
		// The API does not say how many of those are left.
		expect(importState().words).toMatchObject([
			{ value: "relative", people: null },
		]);
		finish(
			"check",
			report({ words: [], refused: [refused(18)], ready: 0, notes: [] }),
		);
		// Out of sight, but still sent: a Family without a usable number is
		// recognised as recorded only through what was chosen for it.
		expect(importState().words).toMatchObject([{ hidden: true }]);
		expect(choicesOf(importState())).toEqual([
			{ list: "relationship", text: "Sepupu Jauh", value: "relative" },
		]);
		expect(hasNewChoices(importState())).toBe(false);
		// Asked about again, it is shown again.
		finish("check", report({ words: [COUSIN], refused: [refused(18)] }));
		expect(importState().words[0]?.hidden).toBeFalsy();
	});

	it("says nothing of who has a word until a check follows a take-over", () => {
		finish("check", report({ words: [{ ...COUSIN, people: 21 }] }));
		// The answer of a take-over still counts everyone it took.
		finish("take", report({ words: [{ ...COUSIN, people: 21 }] }));
		expect(importState().words).toMatchObject([{ people: null }]);
		beginImport("check").fail(null);
		expect(importState().words).toMatchObject([{ people: null }]);
		finish("check", report({ words: [{ ...COUSIN, people: 3 }] }));
		expect(importState().words).toMatchObject([{ people: 3 }]);
	});

	it("keeps what concerns the file itself apart from what was taken", () => {
		const assumed = { code: "citizenship_assumed", row: 0 } as const;
		const gone = { code: "not_living_here", row: 5, name: "KASNO" } as const;
		const notes = [assumed, gone, ...report().notes];
		finish("check", report({ notes }));
		finish("take", report({ notes }));
		expect(importState().report?.notes).toEqual([assumed, gone]);
		expect(importState().taken?.notes).toEqual(report().notes);
	});

	it("takes back a suggestion that is not on offer", () => {
		const hamlet: UnknownWord = {
			list: "hamlet",
			text: "Mawer",
			people: 4,
			suggested: "7d3c",
		};
		finish("check", report({ words: [hamlet, COUSIN] }));
		chooseWord(wordKey(1), "relative");
		keepOffered("hamlet", ["7d3c"]);
		expect(importState().words[0]?.value).toBe("7d3c");
		keepOffered("hamlet", ["91aa"]);
		expect(importState().words.map(({ value }) => value)).toEqual([
			"",
			"relative",
		]);
	});

	describe("after a take-over without an answer", () => {
		const lose = () =>
			beginImport("take").fail({ text: "", again: true, lost: true });

		beforeEach(() => {
			finish("check", report());
		});

		it("tells what it took when the next check finds it recorded", () => {
			lose();
			expect(importState().taken).toBeNull();
			// Typed in between, so not taken.
			familySaved(18);
			finish(
				"check",
				report({
					ready: 0,
					already_recorded: 11,
					notes: [],
					refused: [refused(20)],
				}),
			);
			const { taken } = importState();
			expect(taken).toMatchObject({ families: 10 });
			expect(taken?.notes).toHaveLength(1);
			// Only once.
			finish("check", report({ ready: 0, already_recorded: 11, notes: [] }));
			expect(importState().taken?.families).toBe(10);
		});

		it("tells it as well when the User takes again", () => {
			lose();
			lose();
			finish("take", report({ ready: 0, already_recorded: 10, notes: [] }));
			expect(importState().taken).toMatchObject({
				families: 10,
				notes: [{ row: 7 }],
			});
		});

		it("says nothing of it when it never arrived", () => {
			lose();
			familySaved(18);
			finish("check", report({ already_recorded: 1, refused: [refused(20)] }));
			expect(importState().taken).toBeNull();
			finish("take", report({ already_recorded: 1, refused: [refused(20)] }));
			expect(importState().taken).toMatchObject({ families: 10 });
			expect(importState().taken?.notes).toHaveLength(1);
		});

		it("does not take the twin of a typed Family for a taken one", () => {
			const twin = (row: number): RefusedFamily => ({
				...refused(row),
				problems: [{ code: "family_twice", row, name: "DULLAH" }],
			});
			finish("check", report({ ready: 1, refused: [twin(11), twin(15)] }));
			lose();
			familySaved(11);
			// The API recognises both by their head.
			finish("check", report({ ready: 1, already_recorded: 2, refused: [] }));
			expect(importState().taken).toBeNull();
		});

		it("forgets a refusal that was clear", () => {
			beginImport("take").fail({ text: "", again: false });
			finish("check", report({ ready: 0, already_recorded: 10 }));
			expect(importState().taken).toBeNull();
		});
	});

	it("puts a Family aside and takes it back, also over another check", () => {
		finish("check", report());
		putAside(18);
		finish("check", report());
		expect(leftToType(importState()).map(({ row }) => row)).toEqual([20]);
		expect(asideOf(importState()).map(({ row }) => row)).toEqual([18]);
		takeBack(18);
		expect(leftToType(importState())).toHaveLength(2);
		putAside(18);
		familySaved(18);
		expect(asideOf(importState())).toEqual([]);
	});

	it("gives a Family and its people their ids once", () => {
		finish("check", report());
		const ids = idsOf(18);
		expect(new Set(ids).size).toBe(3);
		expect(idsOf(18)).toEqual(ids);
		// A save may have arrived without an answer before this check.
		finish("check", report());
		expect(idsOf(18)).toEqual(ids);
		expect(idsOf(20)).not.toEqual(ids);
		expect(openRefused(99)).toBeNull();
	});

	it("shows the words that a later check understood", () => {
		finish("check", report());
		openRefused(18);
		const later = refused(18);
		later.draft.members[1] = { name: "ILHAM", relationship: "relative" };
		finish("check", report({ refused: [later] }));
		expect(openRefused(18)?.members[1]?.relationship).toBe("relative");
	});

	it("forgets everything with the residents, and what still comes in", () => {
		finish("check", report());
		familySaved(18);
		const late = beginImport("check");
		forgetPopulation();
		expect(importState()).toMatchObject({
			file: null,
			report: null,
			words: [],
			pending: null,
		});
		late.finish(report());
		late.fail({ text: "Koneksi terputus.", again: true });
		expect(importState()).toMatchObject({ report: null, failure: null });
	});

	it("starts over with another file", () => {
		finish("check", report());
		familySaved(18);
		chooseFile(FILE);
		expect(importState().report).toBeNull();
		finish("check", report());
		expect(leftToType(importState())).toHaveLength(2);
	});
});
