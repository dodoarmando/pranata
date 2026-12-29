import { describe, expect, it } from "@rstest/core";
import type {
	MemberDetail,
	MonthLine,
	Relationship,
	ResidentState,
	Sex,
} from "@/api/generated/model";
import {
	asksNewHead,
	countedLater,
	dateProblem,
	emptyHeader,
	followers,
	headerAfter,
	headerProblem,
	type NewHeadDraft,
	newHeadInput,
	parentsOf,
	withRelationship,
} from "./event-draft";

function member(
	name: string,
	relationship: Relationship,
	sex: Sex = "male",
	state: ResidentState = "active",
): MemberDetail {
	return {
		id: name,
		name,
		relationship,
		sex,
		state,
		nik_mismatch: false,
		unknown_fields: [],
	};
}

const SUTRISNO = member("Sutrisno", "head");
const WAGIYEM = member("Wagiyem", "wife", "female");
const BUDI = member("Budi", "child");
const FAMILY = [SUTRISNO, WAGIYEM, BUDI];

describe("the header of a draft", () => {
	it("starts without a date and with an id of its own", () => {
		const draft = emptyHeader();
		expect(draft.date).toBe("");
		expect(draft.id).not.toBe(emptyHeader().id);
	});

	it("keeps its id over a failed save, and gets another after a saved one", () => {
		const draft = { ...emptyHeader(), date: "05-12-2026" };
		expect(headerAfter(draft, false)).toEqual(draft);
		const next = headerAfter(draft, true);
		expect(next.id).not.toBe(draft.id);
		expect(next.date).toBe(draft.date);
	});
});

describe("asksNewHead", () => {
	it("asks when the head goes and others stay", () => {
		expect(asksNewHead(FAMILY, ["Sutrisno"])).toBe(true);
		expect(asksNewHead(FAMILY, ["Sutrisno", "Budi"])).toBe(true);
	});

	it("asks nothing when the head stays or everyone goes", () => {
		expect(asksNewHead(FAMILY, [])).toBe(false);
		expect(asksNewHead(FAMILY, ["Wagiyem", "Budi"])).toBe(false);
		expect(asksNewHead(FAMILY, ["Sutrisno", "Wagiyem", "Budi"])).toBe(false);
		expect(asksNewHead([SUTRISNO], ["Sutrisno"])).toBe(false);
	});

	it("does not count who died or left before", () => {
		const gone = [
			SUTRISNO,
			member("Karto", "head", "male", "died"),
			member("Rini", "child", "female", "left"),
		];
		expect(asksNewHead(gone, ["Sutrisno"])).toBe(false);
		expect(asksNewHead([...gone, BUDI], ["Karto"])).toBe(false);
	});
});

describe("followers", () => {
	it("keeps the children of a couple the children of whoever follows", () => {
		expect(followers(WAGIYEM, [BUDI, member("Sri", "parent_in_law")])).toEqual({
			Budi: "child",
			Sri: "",
		});
	});

	it("leaves everyone open when somebody else follows", () => {
		expect(followers(BUDI, [WAGIYEM, member("Rini", "child")])).toEqual({
			Wagiyem: "",
			Rini: "",
		});
	});
});

describe("parentsOf", () => {
	it("takes the head and the wife", () => {
		expect(parentsOf(FAMILY)).toEqual({
			father_name: "Sutrisno",
			mother_name: "Wagiyem",
		});
	});

	it("goes by who is the man when the wife is the head", () => {
		expect(
			parentsOf([
				member("Wagiyem", "head", "female"),
				member("Sutrisno", "husband"),
			]),
		).toEqual({ father_name: "Sutrisno", mother_name: "Wagiyem" });
	});

	it("leaves a parent open who is not there", () => {
		expect(parentsOf([member("Wagiyem", "head", "female"), BUDI])).toEqual({
			father_name: "",
			mother_name: "Wagiyem",
		});
	});

	it("leaves out who left", () => {
		expect(
			parentsOf([
				member("Wagiyem", "head", "female"),
				member("Karto", "husband", "male", "left"),
			]).father_name,
		).toBe("");
	});
});

describe("withRelationship", () => {
	const parents = parentsOf(FAMILY);
	const child = { relationship: "child", ...parents };

	it("takes the parents' names away from who is no child of theirs", () => {
		const grandchild = withRelationship(child, "grandchild", parents);
		expect(grandchild).toEqual({
			relationship: "grandchild",
			father_name: "",
			mother_name: "",
		});
		expect(withRelationship(grandchild, "child", parents)).toEqual(child);
	});

	it("keeps what the User typed", () => {
		const typed = { ...child, father_name: "Karto" };
		expect(withRelationship(typed, "grandchild", parents)).toEqual({
			relationship: "grandchild",
			father_name: "Karto",
			mother_name: "",
		});
	});
});

describe("dateProblem", () => {
	it("takes a day until today, as staff type it", () => {
		expect(dateProblem("29-12-2026", "2026-12-29")).toBeNull();
		expect(dateProblem("5/12/2026", "2026-12-29")).toBeNull();
		// Long before the lock: the first open month counts it.
		expect(dateProblem("01-01-2020", "2026-12-29")).toBeNull();
	});

	it("says what is wrong with another", () => {
		expect(dateProblem(" ", "2026-12-29")).toBe("required");
		expect(dateProblem("31-02-2026", "2026-12-29")).toBe("date_unreadable");
		expect(dateProblem("30-12-2026", "2026-12-29")).toBe("event_date_future");
	});
});

describe("headerProblem", () => {
	const problem = (date: string) =>
		headerProblem({ date }, "2026-12-28", [
			WAGIYEM,
			{ ...BUDI, birth_date: "2009-01-02" },
		]);

	it("names the field of the date with what is wrong", () => {
		expect(problem("")).toEqual({ "header.happened_on": "required" });
	});

	it("finds a date before somebody was born", () => {
		expect(problem("01-01-2009")).toEqual({
			"header.happened_on": "before_birth",
		});
		expect(problem("02-01-2009")).toEqual({});
	});
});

describe("countedLater", () => {
	const line = (
		month: string,
		state: MonthLine["state"],
		ended = true,
	): MonthLine => ({ month, state, ended, can: [] });
	const MONTHS = [
		line("2027-01-01", "open", false),
		line("2026-12-01", "open"),
		line("2026-11-01", "closed"),
		line("2026-10-01", "sent"),
	];

	it("says nothing of a month that is open, also when it has ended", () => {
		expect(countedLater("2027-01-04", MONTHS, "2026-10-01")).toBeNull();
		expect(countedLater("2026-12-31", MONTHS, "2026-10-01")).toBeNull();
	});

	it("names the first open month for one that is closed or Sent", () => {
		expect(countedLater("2026-11-30", MONTHS, "2026-10-01")).toBe(
			"Bulan November sudah ditutup. Peristiwa ini dihitung di Desember 2026.",
		);
		expect(countedLater("2026-10-02", MONTHS, "2026-10-01")).toBe(
			"Laporan bulan Oktober sudah terkirim. Peristiwa ini dihitung di Desember 2026.",
		);
	});

	it("names the year of a month in another one", () => {
		const january = [
			line("2027-01-01", "open", false),
			line("2026-12-01", "closed"),
		];
		expect(countedLater("2026-12-31", january, "2026-12-01")).toBe(
			"Bulan Desember 2026 sudah ditutup. Peristiwa ini dihitung di Januari 2027.",
		);
	});

	it("counts what lies before the first month in the first open one", () => {
		expect(countedLater("2026-09-30", MONTHS, "2026-10-01")).toBe(
			"Rekap baru dimulai bulan Oktober 2026. Peristiwa ini dihitung di Desember 2026.",
		);
		// The list is empty while the first month is still to come.
		expect(countedLater("2026-12-29", [], "2027-01-01")).toBe(
			"Rekap baru dimulai bulan Januari 2027. Peristiwa ini dihitung di Januari 2027.",
		);
	});

	it("calls a move or a split a change", () => {
		expect(
			countedLater("2026-11-30", MONTHS, "2026-10-01", "Perubahan"),
		).toContain("Perubahan ini dihitung di Desember 2026.");
	});
});

describe("newHeadInput", () => {
	const family = { id: "KK", updated_at: "token", members: FAMILY };
	const draft: NewHeadDraft = {
		head: "Wagiyem",
		relationships: { Budi: "child" as const },
	};

	it("sends nothing while the head stays", () => {
		expect(newHeadInput(family, ["Budi"], draft, "new_head")).toEqual({
			input: null,
			errors: {},
		});
	});

	it("sends the new head and everyone else who stays", () => {
		expect(newHeadInput(family, ["Sutrisno"], draft, "new_head")).toEqual({
			input: {
				family: "KK",
				updated_at: "token",
				head: "Wagiyem",
				relationships: [{ resident: "Budi", relationship: "child" }],
			},
			errors: {},
		});
	});

	it("asks for what is missing", () => {
		const errorsOf = (going: string[], one = draft) =>
			newHeadInput(family, going, one, "new_heads.0").errors;
		expect(errorsOf(["Sutrisno"], { head: "", relationships: {} })).toEqual({
			"new_heads.0.head": "required",
		});
		expect(
			errorsOf(["Sutrisno"], { head: "Wagiyem", relationships: {} }),
		).toEqual({ "new_heads.0.relationships.Budi": "required" });
		// Whoever was chosen goes as well by now.
		expect(errorsOf(["Sutrisno", "Wagiyem"])).toEqual({
			"new_heads.0.head": "required",
		});
	});
});
