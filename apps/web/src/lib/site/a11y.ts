// The accessibility panel's settings (D-09). They live on <html> as a font
// size and four classes, and persist per device in localStorage.

export const A11Y_STORAGE_KEY = "a11y";

export type A11yState = {
	size?: "87.5%" | "112.5%" | "125%";
	contrast?: boolean;
	solid?: boolean;
	underline?: boolean;
	spacing?: boolean;
};

export type A11yFlag = Exclude<keyof A11yState, "size">;

export const A11Y_SIZES = ["87.5%", "112.5%", "125%"] as const;
export const A11Y_FLAGS: readonly A11yFlag[] = [
	"contrast",
	"solid",
	"underline",
	"spacing",
];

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

// Inlined first in <head> (with the CSP nonce, D-36), so a stored setting
// applies before the first paint. It mirrors readA11y and applyA11y.
export const A11Y_PREPAINT = `try{var s=JSON.parse(localStorage.getItem("${A11Y_STORAGE_KEY}")||"{}")||{},h=document.documentElement;if(${JSON.stringify(A11Y_SIZES)}.indexOf(s.size)>=0)h.style.fontSize=s.size;${JSON.stringify(A11Y_FLAGS)}.forEach(function(k){if(s[k]===true)h.classList.toggle("a11y-"+k,true)})}catch(e){}`;
