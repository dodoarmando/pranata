// The accessibility panel's settings (D-09). They live on <html> as a font
// size and four classes, and persist per device in localStorage.

import { A11Y_FLAGS, A11Y_SIZES, A11Y_STORAGE_KEY } from "./a11y-prepaint";

export { A11Y_FLAGS, A11Y_SIZES, A11Y_STORAGE_KEY };

export type A11yState = {
	size?: "87.5%" | "112.5%" | "125%";
	contrast?: boolean;
	solid?: boolean;
	underline?: boolean;
	spacing?: boolean;
};

export type A11yFlag = Exclude<keyof A11yState, "size">;

export function applyA11y(state: A11yState, root: HTMLElement): void {
	root.style.fontSize = state.size ?? "";
	for (const flag of A11Y_FLAGS) {
		root.classList.toggle(`a11y-${flag}`, Boolean(state[flag]));
	}
}

// The stored state, keeping only values the panel offers. Storage can be
// missing, full or blocked (private mode): that reads as no settings.
export function readA11y(): A11yState {
	try {
		const raw: unknown = JSON.parse(
			localStorage.getItem(A11Y_STORAGE_KEY) ?? "{}",
		);
		if (!raw || typeof raw !== "object") return {};
		const data = raw as Record<string, unknown>;
		const state: A11yState = {};
		const size = A11Y_SIZES.find((s) => s === data.size);
		if (size) state.size = size;
		for (const flag of A11Y_FLAGS) if (data[flag] === true) state[flag] = true;
		return state;
	} catch {
		return {};
	}
}

export function saveA11y(state: A11yState): void {
	try {
		localStorage.setItem(A11Y_STORAGE_KEY, JSON.stringify(state));
	} catch {
		// Blocked storage: the setting lasts for this page only.
	}
}

// The pre-paint script lives in its own module, so the entry chunk, which
// inlines it from __root, does not carry the panel's helpers (D-08).
export { A11Y_PREPAINT } from "./a11y-prepaint";
