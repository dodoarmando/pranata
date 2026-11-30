import { describe, expect, it } from "@rstest/core";
import {
	downscaleImage,
	fitWithin,
	outputType,
	renamedFor,
} from "./downscale-image";

describe("fitWithin", () => {
	it("keeps images that already fit", () => {
		expect(fitWithin(1200, 800, 2560)).toEqual({ width: 1200, height: 800 });
	});

	it("scales the longest edge down and keeps the ratio", () => {
		expect(fitWithin(4000, 3000, 2000)).toEqual({ width: 2000, height: 1500 });
		expect(fitWithin(3000, 6000, 2000)).toEqual({ width: 1000, height: 2000 });
	});
});

describe("outputType", () => {
	it("keeps transparency for png and webp", () => {
		expect(outputType("image/png")).toBe("image/webp");
		expect(outputType("image/webp")).toBe("image/webp");
	});

	it("uses jpeg for everything else", () => {
		expect(outputType("image/jpeg")).toBe("image/jpeg");
		expect(outputType("image/heic")).toBe("image/jpeg");
	});
});

describe("renamedFor", () => {
	it("swaps the extension to match the type", () => {
		expect(renamedFor("logo.png", "image/webp")).toBe("logo.webp");
		expect(renamedFor("foto", "image/jpeg")).toBe("foto.jpg");
		expect(renamedFor("a.b.png", "image/png")).toBe("a.b.png");
	});
});

describe("downscaleImage", () => {
	it("passes non-images through untouched", async () => {
		const file = new File(["%PDF"], "a.pdf", { type: "application/pdf" });
		expect(await downscaleImage(file)).toBe(file);
	});
});
