import { describe, expect, it } from "@rstest/core";
import { eventSearch } from "./event-search";

const ID = "0197b2f0-1111-7222-8333-444455556666";

describe("eventSearch", () => {
	it("takes the ids of a Family and a Resident", () => {
		expect(eventSearch({ keluarga: ID, warga: ID })).toEqual({
			keluarga: ID,
			warga: ID,
		});
	});

	it("takes nothing else, as an address names nobody", () => {
		expect(
			eventSearch({ keluarga: "Sutrisno", warga: 12, nama: "Budi" }),
		).toStrictEqual({ keluarga: undefined, warga: undefined });
	});
});
