import { afterEach, describe, expect, it } from "@rstest/core";
import { loadDocument } from "./document-load";

const globals = globalThis as { window?: unknown };
const original = globals.window;

// A window at `current` that records the addresses it is sent to.
function stubWindow(current: string): string[] {
	const assigned: string[] = [];
	globals.window = {
		location: {
			href: current,
			assign: (href: string) => assigned.push(href),
		},
	};
	return assigned;
}

afterEach(() => {
	globals.window = original;
});

describe("loadDocument", () => {
	it("loads another address as a document", () => {
		const assigned = stubWindow("https://desa.test/admin");
		void loadDocument({
			location: { href: "/berita?halaman=2" },
			preload: false,
		});
		expect(assigned).toEqual(["https://desa.test/berita?halaman=2"]);
	});

	it("never navigates for a preload", async () => {
		const assigned = stubWindow("https://desa.test/admin");
		await expect(
			loadDocument({ location: { href: "/berita" }, preload: true }),
		).rejects.toThrow();
		expect(assigned).toEqual([]);
	});

	it("does not load the address it is already on again", async () => {
		const assigned = stubWindow("https://desa.test/berita?halaman=2");
		await expect(
			loadDocument({ location: { href: "/berita?halaman=2" }, preload: false }),
		).rejects.toThrow();
		expect(assigned).toEqual([]);
	});
});
