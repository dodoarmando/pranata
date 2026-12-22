import { describe, expect, it } from "@rstest/core";
import type { SignInPhoto } from "@/api/generated/model";
import { keyDelta, photoSlides, step } from "./login-carousel";

describe("step", () => {
	it("wraps forward past the last slide", () => {
		expect(step(4, 1, 5)).toBe(0);
	});

	it("wraps backward past the first slide", () => {
		expect(step(0, -1, 5)).toBe(4);
	});

	it("moves within the range", () => {
		expect(step(2, 1, 5)).toBe(3);
	});
});

describe("keyDelta", () => {
	it("moves forward on ArrowRight, wrapping at the last slide", () => {
		expect(step(4, keyDelta("ArrowRight"), 5)).toBe(0);
	});

	it("moves back on ArrowLeft, wrapping at the first slide", () => {
		expect(step(0, keyDelta("ArrowLeft"), 5)).toBe(4);
	});

	it("ignores other keys", () => {
		expect(keyDelta("Enter")).toBe(0);
	});
});

describe("photoSlides", () => {
	const photo = (
		id: string,
		widths: number[],
		caption: string,
	): SignInPhoto => ({
		caption,
		photo: {
			id,
			variants: widths.map((width) => ({
				width,
				url: `/media/ab/${id}-${width}.webp`,
			})),
		},
	});

	it("shows the smallest variant of 960 px or wider, captioned with the album", () => {
		const [slide] = photoSlides([
			photo("a", [480, 720, 1280], "Tujuh belasan"),
		]);
		expect(slide).toEqual({
			id: "a",
			tab: "Tujuh belasan",
			title: "Tujuh belasan",
			description: "",
			image: { src: "/media/ab/a-1280.webp" },
		});
	});

	it("leaves out a photo without variants and a repeated one", () => {
		const slides = photoSlides([
			photo("a", [480], "Satu"),
			photo("b", [], "Dua"),
			photo("a", [480], "Tiga"),
		]);
		expect(slides.map((slide) => slide.title)).toEqual(["Satu"]);
	});

	it("is empty without photos", () => {
		expect(photoSlides([])).toEqual([]);
	});
});
