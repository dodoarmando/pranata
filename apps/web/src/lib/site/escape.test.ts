import { describe, expect, it } from "@rstest/core";
import { listenForEscape, pushEscape } from "./escape";

// The one listener, with a stand-in document: what a press of Escape closes.
function escapeKey() {
	let listener: (event: { key: string }) => void = () => {};
	globalThis.document = {
		addEventListener: (_type: string, added: typeof listener) => {
			listener = added;
		},
		removeEventListener: () => {},
		querySelector: () => null,
	} as unknown as Document;
	listenForEscape();
	return () => listener({ key: "Escape" });
}

describe("pushEscape", () => {
	it("leaves other layers alone when a layer is taken out twice", () => {
		const press = escapeKey();
		const closed: string[] = [];
		const removeFirst = pushEscape(() => closed.push("first"));
		const removeSecond = pushEscape(() => closed.push("second"));
		removeFirst();
		removeFirst();
		press();
		expect(closed).toEqual(["second"]);
		removeSecond();
	});
});
