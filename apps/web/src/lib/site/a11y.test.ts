import { describe, expect, it } from "@rstest/core";
import { A11Y_PREPAINT, A11Y_STORAGE_KEY, applyA11y } from "./a11y";

// A stand-in for <html>: rstest runs without a DOM.
function fakeRoot() {
	const classes = new Set<string>();
	const root = {
		style: { fontSize: "" },
		classList: {
			toggle(name: string, force?: boolean) {
				const on = force ?? !classes.has(name);
				if (on) classes.add(name);
				else classes.delete(name);
				return on;
			},
			contains: (name: string) => classes.has(name),
		},
	};
	return { root, classes };
}

function runPrepaint(storage: unknown, root: unknown) {
	new Function("localStorage", "document", A11Y_PREPAINT)(storage, {
		documentElement: root,
	});
}

describe("applyA11y", () => {
	it("apply sets size and classes", () => {
		const { root, classes } = fakeRoot();
		applyA11y(
			{ size: "125%", contrast: true, underline: true },
			root as unknown as HTMLElement,
		);
		expect(root.style.fontSize).toBe("125%");
		expect([...classes].sort()).toEqual(["a11y-contrast", "a11y-underline"]);

		applyA11y({ solid: true, spacing: true }, root as unknown as HTMLElement);
		expect(root.style.fontSize).toBe("");
		expect([...classes].sort()).toEqual(["a11y-solid", "a11y-spacing"]);
	});
});

describe("A11Y_PREPAINT", () => {
	it("prepaint survives broken storage", () => {
		const { root, classes } = fakeRoot();
		const throwing = {
			getItem() {
				throw new Error("SecurityError");
			},
		};
		expect(() => runPrepaint(throwing, root)).not.toThrow();
		expect(() => runPrepaint(undefined, root)).not.toThrow();
		const garbage = { getItem: () => "{not json" };
		expect(() => runPrepaint(garbage, root)).not.toThrow();
		expect(root.style.fontSize).toBe("");
		expect(classes.size).toBe(0);
	});

	it("prepaint applies the stored state", () => {
		const { root, classes } = fakeRoot();
		const stored = JSON.stringify({ size: "112.5%", spacing: true });
		const storage = {
			getItem: (key: string) => (key === A11Y_STORAGE_KEY ? stored : null),
		};
		runPrepaint(storage, root);
		expect(root.style.fontSize).toBe("112.5%");
		expect([...classes]).toEqual(["a11y-spacing"]);
	});

	it("prepaint ignores a size it does not offer", () => {
		const { root } = fakeRoot();
		const storage = { getItem: () => JSON.stringify({ size: "900%" }) };
		runPrepaint(storage, root);
		expect(root.style.fontSize).toBe("");
	});
});
