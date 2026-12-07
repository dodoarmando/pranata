import { describe, expect, it } from "@rstest/core";
import type { Amounts } from "@/api/generated/model";
import {
	basisPoints,
	formatPercent,
	LINE_KEYS,
	LINE_LABELS,
	toAmounts,
	totals,
	toValues,
	versionLabel,
	versionTabLabel,
} from "./apbdes";

const PROTOTYPE: Amounts = {
	income: {
		pad: 120_000_000,
		dana_desa: 1_200_000_000,
		tax_share: 0,
		add: 800_000_000,
		province_aid: 0,
		regency_aid: 0,
		other: 300_000_000,
	},
	spending: {
		governance: 792_000_000,
		development: 1_000_000_000,
		community: 200_000_000,
		empowerment: 385_000_000,
		emergency: 0,
	},
	financing: { receipts: 45_000_000, expenditures: 0 },
};

describe("totals", () => {
	it("adds up the prototype year", () => {
		expect(totals(PROTOTYPE)).toEqual({
			income: 2_420_000_000,
			spending: 2_377_000_000,
			surplus: 43_000_000,
			net_financing: 45_000_000,
			remaining: 88_000_000,
		});
	});

	it("shows a deficit as negative", () => {
		const deficit: Amounts = {
			...PROTOTYPE,
			spending: { ...PROTOTYPE.spending, emergency: 100_000_000 },
			financing: { receipts: 45_000_000, expenditures: 50_000_000 },
		};
		const t = totals(deficit);
		expect(t.surplus).toBe(-57_000_000);
		expect(t.net_financing).toBe(-5_000_000);
		expect(t.remaining).toBe(-62_000_000);
	});
});

describe("basisPoints", () => {
	it("rounds half up", () => {
		expect(basisPoints(792, 2377)).toBe(3332);
		expect(basisPoints(1, 20_000)).toBe(1);
		expect(basisPoints(3, 20_000)).toBe(2);
		expect(basisPoints(1, 30_000)).toBe(0);
		expect(basisPoints(5, 5)).toBe(10_000);
	});

	it("is null without a whole", () => {
		expect(basisPoints(10, 0)).toBeNull();
	});

	it("does not lose precision at 10^15", () => {
		const max = 1_000_000_000_000_000;
		expect(basisPoints(max, max)).toBe(10_000);
		expect(basisPoints(max, 7 * max)).toBe(1429);
	});
});

describe("formatPercent", () => {
	it("writes basis points with a decimal comma", () => {
		expect(formatPercent(3332)).toBe("33,32%");
		expect(formatPercent(10_000)).toBe("100,00%");
		expect(formatPercent(5)).toBe("0,05%");
		expect(formatPercent(null)).toBe("—");
	});
});

describe("versionLabel", () => {
	it("names the initial budget and the amendments", () => {
		expect(versionLabel(1)).toBe("APBDes");
		expect(versionLabel(2)).toBe("APBDes Perubahan");
		expect(versionLabel(3)).toBe("APBDes Perubahan ke-2");
		expect(versionTabLabel(1)).toBe("APBDes");
		expect(versionTabLabel(2)).toBe("Perubahan");
		expect(versionTabLabel(3)).toBe("Perubahan ke-2");
	});
});

describe("lines", () => {
	it("has the fourteen keys with a label each", () => {
		expect(LINE_KEYS).toHaveLength(14);
		for (const key of LINE_KEYS) expect(LINE_LABELS[key]).toBeTruthy();
	});

	it("round-trips amounts through the flat values", () => {
		expect(toAmounts(toValues(PROTOTYPE))).toEqual(PROTOTYPE);
		expect(toValues(PROTOTYPE)["income.dana_desa"]).toBe(1_200_000_000);
	});
});
