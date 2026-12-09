import { describe, expect, it } from "@rstest/core";
import { xmlEscape } from "./xml";

describe("xmlEscape", () => {
	it("escapes the five entities", () => {
		expect(xmlEscape(`<a href="x">Tom & Jerry's</a>`)).toBe(
			"&lt;a href=&quot;x&quot;&gt;Tom &amp; Jerry&apos;s&lt;/a&gt;",
		);
	});
});
