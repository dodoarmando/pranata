import { describe, expect, it } from "@rstest/core";
import { pickVariant } from "./media";

const variant = (width: number) => ({ url: `/media/a-${width}.webp`, width });
// Out of order on purpose: the rule does not depend on the list's order.
const VARIANTS = [variant(1920), variant(480), variant(1280)];

describe("pickVariant", () => {
	it("picks the smallest variant at least as wide", () => {
		expect(pickVariant(VARIANTS, 500)?.width).toBe(1280);
		expect(pickVariant(VARIANTS, 1280)?.width).toBe(1280);
		expect(pickVariant(VARIANTS)?.width).toBe(1280);
	});

	it("falls back to the widest", () => {
		expect(pickVariant(VARIANTS, 2400)?.width).toBe(1920);
		expect(pickVariant(VARIANTS, Number.POSITIVE_INFINITY)?.width).toBe(1920);
	});

	it("is undefined for an empty list", () => {
		expect(pickVariant([], 720)).toBeUndefined();
	});
});
