import { beforeEach, describe, expect, it } from "@rstest/core";
import type {
	ImportReport,
	RefusedFamily,
	UnknownWord,
} from "@/api/generated/model";
import { forgetPopulation } from "./forget";
import {
	beginImport,
	choicesOf,
	chooseFile,
	chooseWord,
	familySaved,
	hasNewChoices,
	importState,
	leftToType,
	openRefused,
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
	beforeEach(() => chooseFile(FILE));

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
