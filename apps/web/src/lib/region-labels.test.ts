import { describe, expect, it } from "@rstest/core";
import {
	hamletLabel,
	headTitle,
	regencyLabel,
	rtLabel,
	unitNumber,
	withoutTerm,
} from "./region-labels";

describe("region labels", () => {
	it("pads a unit number to three digits", () => {
		expect(unitNumber(7)).toBe("007");
		expect(unitNumber(12)).toBe("012");
		expect(unitNumber(123)).toBe("123");
	});

	it("puts the Hamlet term before its name", () => {
		expect(hamletLabel("Banjar", "I Cikadu")).toBe("Banjar I Cikadu");
	});

	it("names the head of a Hamlet after the term", () => {
		expect(headTitle("Banjar")).toBe("Kepala Banjar");
	});

	it("regencyLabel keeps Kota and shortens every Kabupaten", () => {
		expect(regencyLabel("Kabupaten Pelalawan")).toBe("Kab. Pelalawan");
		expect(regencyLabel("Kabupaten Administrasi Kepulauan Seribu")).toBe(
			"Kab. Administrasi Kepulauan Seribu",
		);
		expect(regencyLabel("Kota Pekanbaru")).toBe("Kota Pekanbaru");
		expect(regencyLabel("Kota Administrasi Jakarta Pusat")).toBe(
			"Kota Administrasi Jakarta Pusat",
		);
	});
});

describe("rtLabel", () => {
	it("names the RW, or the Hamlet where there are no RWs", () => {
		const place = { rt: 3, rw: 1, hamlet: "Mawar" };
		expect(rtLabel(place, "Dusun")).toBe("RT 003 RW 001");
		expect(rtLabel({ ...place, rw: null }, "Dusun")).toBe("RT 003 Dusun Mawar");
	});
});

describe("withoutTerm", () => {
	it("drops the word the site writes in front itself", () => {
		expect(withoutTerm("Dusun Mekar Sari", "Dusun")).toBe("Mekar Sari");
		expect(withoutTerm(" dusun  Mekar", "Dusun")).toBe("Mekar");
	});

	it("keeps a name that only starts alike, or is nothing but the word", () => {
		expect(withoutTerm("Dusunan", "Dusun")).toBe("Dusunan");
		expect(withoutTerm("Dusun", "Dusun")).toBe("Dusun");
		expect(withoutTerm("Mekar Dusun Baru", "Dusun")).toBe("Mekar Dusun Baru");
	});
});
