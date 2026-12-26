import { expect, it } from "@rstest/core";
import type { RtProgress } from "@/api/generated/model";
import { checkCounts, missingText } from "./progress-table";

const NOTHING = {
	birth_date: 0,
	citizenship: 0,
	nik: 0,
	card_number: 0,
	marital_status: 0,
};

const rt = (
	families: number,
	checked: boolean,
	changed = false,
): RtProgress => ({
	place: { rt_id: "", rt: 1, rw: 1, hamlet_id: "", hamlet: "Mawar" },
	families,
	residents: families,
	missing: NOTHING,
	checked_at: checked ? "2026-11-25T01:02:03Z" : null,
	changed_since_check: changed,
});

it("counts an RT that changed since its check apart", () => {
	expect(
		checkCounts([rt(3, true), rt(2, true, true), rt(1, false), rt(0, false)]),
	).toEqual({ filled: 3, checked: 1, changed: 1 });
	// Its last Family is gone: nothing is left to check.
	expect(checkCounts([rt(0, true, true)])).toEqual({
		filled: 0,
		checked: 0,
		changed: 0,
	});
});

it("names what is missing, and nothing when all is there", () => {
	expect(missingText({ ...NOTHING, nik: 4, birth_date: 1 })).toBe(
		"1 tanggal lahir, 4 NIK",
	);
	expect(missingText(NOTHING)).toBeNull();
});
