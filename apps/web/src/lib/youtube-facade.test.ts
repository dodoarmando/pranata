import { beforeAll, describe, expect, it } from "@rstest/core";
import { installYoutubeFacade } from "./youtube-facade";

// No DOM in the unit environment: just enough of one for the click handler.
class FakeElement {
	replaced: unknown = null;
	constructor(private readonly videoId: string) {}
	get dataset() {
		return { videoId: this.videoId };
	}
	closest() {
		return this;
	}
	replaceWith(node: unknown) {
		this.replaced = node;
	}
}

class FakeFrame {
	tabIndex = -1;
	focused = false;
	src = "";
	focus() {
		this.focused = true;
	}
}

let click: (event: unknown) => void;

beforeAll(() => {
	const g = globalThis as Record<string, unknown>;
	g.Element = FakeElement;
	g.document = {
		addEventListener: (_type: string, handler: typeof click) => {
			click = handler;
		},
		createElement: () => new FakeFrame(),
	};
	installYoutubeFacade();
});

function press(init: Record<string, unknown> = {}) {
	const facade = new FakeElement("M7lc1UVf-VE");
	let prevented = false;
	click({
		button: 0,
		defaultPrevented: false,
		target: facade,
		preventDefault: () => {
			prevented = true;
		},
		...init,
	});
	return { facade, prevented: () => prevented };
}

describe("youtube facade", () => {
	it("a plain click loads the player", () => {
		const { facade, prevented } = press();
		expect(prevented()).toBe(true);
		expect((facade.replaced as FakeFrame).src).toContain(
			"https://www.youtube-nocookie.com/embed/M7lc1UVf-VE",
		);
	});

	it("modifier click is left alone", () => {
		for (const init of [
			{ ctrlKey: true },
			{ metaKey: true },
			{ shiftKey: true },
			{ altKey: true },
			{ button: 1 },
			{ button: 2 },
		]) {
			const { facade, prevented } = press(init);
			expect(prevented()).toBe(false);
			expect(facade.replaced).toBeNull();
		}
	});

	it("iframe takes focus", () => {
		const { facade } = press();
		const frame = facade.replaced as FakeFrame;
		expect(frame.tabIndex).toBe(0);
		expect(frame.focused).toBe(true);
	});
});
