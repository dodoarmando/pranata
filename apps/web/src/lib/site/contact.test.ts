import { describe, expect, it } from "@rstest/core";
import { telHref, whatsappHref } from "./contact";

describe("telHref", () => {
	it("keeps only digits and the plus", () => {
		expect(telHref("(0761) 000-017")).toBe("tel:0761000017");
		expect(telHref("+62 812-0000-2017")).toBe("tel:+6281200002017");
	});
});

describe("whatsappHref", () => {
	it("turns a local number into the international one", () => {
		expect(whatsappHref("0812-0000-2017")).toBe("https://wa.me/6281200002017");
	});

	it("keeps a number that has its country code", () => {
		expect(whatsappHref("+62 812 0000 2017")).toBe(
			"https://wa.me/6281200002017",
		);
	});
});
