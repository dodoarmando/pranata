import { afterEach, beforeEach, expect, it, rs } from "@rstest/core";
import { forgetPopulation } from "./forget";
import { familySearch, filterCount, peopleSearch } from "./search-store";

beforeEach(() => {
	rs.useFakeTimers();
	forgetPopulation();
});

afterEach(() => {
	rs.useRealTimers();
});

it("asks once the typing pauses", () => {
	peopleSearch.type("sut");
	rs.advanceTimersByTime(200);
	peopleSearch.type(" sutrisno ");
	rs.advanceTimersByTime(200);
	expect(peopleSearch.current().text).toBe(" sutrisno ");
	expect(peopleSearch.current().asked).toEqual({ filter: {}, page: 1 });
	rs.advanceTimersByTime(100);
	expect(peopleSearch.current().asked).toEqual({
		filter: { text: "sutrisno" },
		page: 1,
	});
});

it("asks at once for a choice, with what stands in the box", () => {
	peopleSearch.type("sutrisno");
	peopleSearch.choose({ sex: "male", rt_id: undefined });
	expect(peopleSearch.current().asked.filter).toEqual({
		text: "sutrisno",
		sex: "male",
	});
	peopleSearch.choose({ sex: undefined });
	expect(peopleSearch.current().asked.filter).toEqual({ text: "sutrisno" });
});

it("waits for the end of a choice that is typed", () => {
	peopleSearch.choose({ age_from: 1 }, true);
	peopleSearch.choose({ age_from: 17 }, true);
	expect(peopleSearch.current().asked.filter).toEqual({});
	rs.runAllTimers();
	expect(peopleSearch.current().asked.filter).toEqual({ age_from: 17 });
});

it("starts at the first page again only for another search", () => {
	peopleSearch.type("sutrisno");
	rs.runAllTimers();
	peopleSearch.goTo(3);
	peopleSearch.type("sutrisno ");
	rs.runAllTimers();
	expect(peopleSearch.current().asked.page).toBe(3);
	peopleSearch.type("sutrisna");
	rs.runAllTimers();
	expect(peopleSearch.current().asked.page).toBe(1);
});

it("clears the filters and keeps the text", () => {
	familySearch.type("sutrisno");
	familySearch.choose({ card_number_missing: true });
	familySearch.clear();
	expect(familySearch.current().asked.filter).toEqual({ text: "sutrisno" });
	expect(filterCount(familySearch.current().filter)).toBe(0);
});

it("looks for one filter alone, whatever was searched for before", () => {
	familySearch.choose({ card_number_missing: true });
	familySearch.type("sutrisno");
	familySearch.only({ rt_id: "3" });
	rs.runAllTimers();
	expect(familySearch.current()).toEqual({
		text: "",
		filter: { rt_id: "3" },
		asked: { filter: { rt_id: "3" }, page: 1 },
	});
	familySearch.clear();
});

it("counts an age from and to as one filter", () => {
	expect(filterCount({})).toBe(0);
	expect(filterCount({ age_from: 0, age_to: 5, sex: "male" })).toBe(2);
});

it("forgets both searches, also one that was still being typed", () => {
	peopleSearch.type("sutrisno");
	rs.runAllTimers();
	peopleSearch.type("wagiyem");
	familySearch.choose({ changed_since_check: true });
	forgetPopulation();
	rs.runAllTimers();
	for (const store of [peopleSearch, familySearch]) {
		expect(store.current()).toEqual({
			text: "",
			filter: {},
			asked: { filter: {}, page: 1 },
		});
	}
});
